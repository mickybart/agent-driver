//! Daemon loop (see docs/architecture.md): poll the input adapter for tasks, run each
//! through the agent adapter, finalize with the output adapter, then wait for new tasks
//! or quit.

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use tracing::{error, info};

use crate::contracts::agent::{Agent, AgentError};
use crate::contracts::input::{Input, InputError, Task};
use crate::contracts::output::{Artifact, Output, OutputError};
use crate::core::prompt;

/// How long the daemon sleeps when no task is pending (polling watch, ADR-002).
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Runs the daemon loop: tasks from the [`Input`] are processed sequentially through the
/// given [`Agent`] and finalized by the [`Output`].
pub struct Runner<I, O, A> {
    agent: A,
    input: I,
    output: O,
    quit: bool,
    ending: String,
}

impl<I: Input, O: Output, A: Agent> Runner<I, O, A> {
    /// Build the runner from the selected adapters and the daemon settings: `quit` stops
    /// the loop when no task is left, `ending` holds the precomputed ending steps appended
    /// to each task prompt.
    pub fn new(agent: A, input: I, output: O, quit: bool, ending: String) -> Self {
        Self {
            agent,
            input,
            output,
            quit,
            ending,
        }
    }

    /// Main daemon loop: process tasks until the input is empty and we must quit,
    /// or until an agent or adapter error stops the program (ADR-006).
    pub fn run_loop(&mut self) -> Result<(), RunnerError> {
        self.agent.prepare()?;
        let mut idle = false;
        loop {
            match self.input.poll()? {
                Some(task) => {
                    if idle {
                        info!("new task detected");
                        idle = false;
                    }
                    self.process(&task)?;
                }
                None if self.quit => return Ok(()),
                None => {
                    if !idle {
                        info!("no more tasks, waiting for new ones (quit = false)");
                        idle = true;
                    }
                    sleep(POLL_INTERVAL);
                }
            }
        }
    }

    /// Run one task through the agent and finalize it on success, logging the lifecycle.
    fn process(&mut self, task: &Task) -> Result<(), RunnerError> {
        info!(id = %task.id, "task started");
        let started = Instant::now();

        let result = self.run_task(task);
        match result {
            Ok(()) => {
                info!(
                    id = %task.id,
                    elapsed = format_duration(started.elapsed()),
                    "task finished"
                );
                Ok(())
            }
            Err(err) => {
                error!(
                    id = %task.id,
                    elapsed = format_duration(started.elapsed()),
                    "task failed: {err}"
                );
                Err(err)
            }
        }
    }

    /// Run one task: prompted copy, agent execution, finalize through the output adapter.
    fn run_task(&mut self, task: &Task) -> Result<(), RunnerError> {
        let content = prompt::prompted_content(&task.content, &self.ending);
        let prompted = prompt::write_prompted_file(&task.id, &content)?;
        let instruction = prompt::instruction_for(prompted.path());
        self.agent.run(&instruction)?;

        let stem = Path::new(&task.id)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let artifacts = [Artifact {
            name: format!("{stem}-prompted.md"),
            content,
        }];
        self.output.finalize(task, &artifacts)?;
        Ok(())
    }
}

/// Errors that can stop the daemon loop.
#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    #[error(transparent)]
    Input(#[from] InputError),

    #[error(transparent)]
    Output(#[from] OutputError),

    #[error(transparent)]
    Prompt(#[from] prompt::PromptError),

    #[error(transparent)]
    Agent(#[from] AgentError),
}

/// Human-readable duration for logs (e.g. "1.3s", "420ms").
fn format_duration(duration: Duration) -> String {
    if duration.as_secs() >= 1 {
        format!("{:.1}s", duration.as_secs_f64())
    } else {
        format!("{}ms", duration.as_millis())
    }
}
#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::Path;
    use std::rc::Rc;

    use crate::adapters::folder_input::{FolderInput, FolderInputConfig};
    use crate::adapters::folder_output::{FolderOutput, FolderOutputConfig};
    use crate::contracts::agent::AgentError;
    use crate::contracts::output::OutputError;
    use crate::core::prompt;

    use super::*;

    /// Agent stub recording the instructions it received (shared with the test via `Rc`).
    #[derive(Clone)]
    struct MockAgent {
        instructions: Rc<RefCell<Vec<String>>>,
        fail: bool,
    }

    impl MockAgent {
        fn new() -> Self {
            Self {
                instructions: Rc::new(RefCell::new(Vec::new())),
                fail: false,
            }
        }

        fn failing() -> Self {
            Self {
                instructions: Rc::new(RefCell::new(Vec::new())),
                fail: true,
            }
        }
    }

    impl Agent for MockAgent {
        fn run(&self, instruction: &str) -> Result<(), AgentError> {
            if self.fail {
                return Err(AgentError::NonZeroExit {
                    command: "mock-agent".to_string(),
                    code: Some(1),
                });
            }
            self.instructions.borrow_mut().push(instruction.to_string());
            Ok(())
        }
    }

    /// Input stub providing a fixed list of tasks, then nothing.
    struct MockInput {
        tasks: Vec<Task>,
    }

    impl Input for MockInput {
        fn poll(&mut self) -> Result<Option<Task>, InputError> {
            Ok(if self.tasks.is_empty() {
                None
            } else {
                Some(self.tasks.remove(0))
            })
        }
    }

    /// Output stub recording the finalized tasks and their artifacts.
    type Finalized = Vec<(Task, Vec<Artifact>)>;

    #[derive(Clone, Default)]
    struct MockOutput {
        finalized: Rc<RefCell<Finalized>>,
    }

    impl Output for MockOutput {
        fn finalize(&mut self, task: &Task, artifacts: &[Artifact]) -> Result<(), OutputError> {
            self.finalized
                .borrow_mut()
                .push((task.clone(), artifacts.to_vec()));
            Ok(())
        }
    }

    fn task(id: &str) -> Task {
        Task {
            id: id.to_string(),
            content: format!("# {id}\n"),
        }
    }

    /// Build the real folder adapters over a temp workspace (`tasks/` and `completed/`).
    fn folder_adapters(dir: &Path) -> (FolderInput, FolderOutput) {
        fs::create_dir_all(dir.join("tasks")).unwrap();
        let input = FolderInput::new(FolderInputConfig {
            folder: dir.join("tasks").display().to_string(),
        })
        .unwrap();
        let output = FolderOutput::new(FolderOutputConfig {
            tasks: dir.join("tasks").display().to_string(),
            completed: dir.join("completed").display().to_string(),
        });
        (input, output)
    }

    fn write_task(dir: &Path, name: &str, content: &str) {
        fs::create_dir_all(dir.join("tasks")).unwrap();
        fs::write(dir.join("tasks").join(name), content).unwrap();
    }

    #[test]
    fn tasks_are_finalized_with_their_prompted_artifact() {
        let agent = MockAgent::new();
        let seen = agent.instructions.clone();
        let output = MockOutput::default();
        let finalized = output.finalized.clone();

        let mut runner = Runner::new(
            agent,
            MockInput {
                tasks: vec![task("001-first.md"), task("002-second.md")],
            },
            output,
            true,
            prompt::ending_steps(true, true),
        );
        runner.run_loop().unwrap();

        assert_eq!(seen.borrow().len(), 2);
        assert!(seen.borrow()[0].contains("001"));
        assert!(seen.borrow()[1].contains("002"));

        let finalized = finalized.borrow();
        assert_eq!(finalized.len(), 2);
        assert_eq!(finalized[0].0.id, "001-first.md");
        assert_eq!(finalized[1].0.id, "002-second.md");

        let artifacts = &finalized[0].1;
        assert_eq!(artifacts.len(), 1);
        assert_eq!(artifacts[0].name, "001-first-prompted.md");
        assert!(artifacts[0].content.starts_with("# 001-first.md\n"));
        assert!(artifacts[0].content.contains("## Verify"));
        assert!(artifacts[0].content.contains("## Commit changes"));
    }

    #[test]
    fn tasks_run_in_order_and_are_archived_with_the_folder_adapters() {
        let dir = tempfile::tempdir().unwrap();
        write_task(dir.path(), "001-first.md", "# first\n");
        write_task(dir.path(), "002-second.md", "# second\n");

        let (input, output) = folder_adapters(dir.path());
        let agent = MockAgent::new();
        let seen = agent.instructions.clone();
        let mut runner = Runner::new(agent, input, output, true, prompt::ending_steps(true, true));
        runner.run_loop().unwrap();

        assert_eq!(seen.borrow().len(), 2);
        assert!(seen.borrow()[0].contains("001"));
        assert!(seen.borrow()[1].contains("002"));

        let completed = dir.path().join("completed");
        for name in [
            "001-first.md",
            "001-first-prompted.md",
            "002-second.md",
            "002-second-prompted.md",
        ] {
            assert!(completed.join(name).is_file(), "missing {name}");
        }
        assert!(
            fs::read_dir(dir.path().join("tasks"))
                .unwrap()
                .next()
                .is_none()
        );

        // The archived prompted copy extends the task with the ending steps.
        let prompted = fs::read_to_string(completed.join("001-first-prompted.md")).unwrap();
        assert!(prompted.starts_with("# first\n"));
        assert!(prompted.contains("## Verify"));
        assert!(prompted.contains("## Commit changes"));
    }

    #[test]
    fn ending_steps_can_be_disabled() {
        let dir = tempfile::tempdir().unwrap();
        write_task(dir.path(), "001-task.md", "# task\n");

        let (input, output) = folder_adapters(dir.path());
        let mut runner = Runner::new(MockAgent::new(), input, output, true, String::new());
        runner.run_loop().unwrap();

        let prompted =
            fs::read_to_string(dir.path().join("completed").join("001-task-prompted.md")).unwrap();
        assert_eq!(prompted, "# task\n");
    }

    #[test]
    fn agent_error_stops_the_loop() {
        let dir = tempfile::tempdir().unwrap();
        write_task(dir.path(), "001-task.md", "# task\n");

        let (input, output) = folder_adapters(dir.path());
        let mut runner = Runner::new(
            MockAgent::failing(),
            input,
            output,
            true,
            prompt::ending_steps(true, true),
        );
        let err = runner.run_loop().unwrap_err();
        assert!(matches!(err, RunnerError::Agent(_)), "{err}");

        // The failed task is not finalized and stays in the input folder.
        assert!(dir.path().join("tasks").join("001-task.md").is_file());
        assert!(!dir.path().join("completed").exists());
    }

    #[test]
    fn empty_input_quits_when_configured() {
        let dir = tempfile::tempdir().unwrap();
        let (input, output) = folder_adapters(dir.path());
        let agent = MockAgent::new();
        let seen = agent.instructions.clone();

        let mut runner = Runner::new(agent, input, output, true, String::new());
        runner.run_loop().unwrap();
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn durations_format_for_logs() {
        assert_eq!(format_duration(Duration::from_millis(420)), "420ms");
        assert_eq!(format_duration(Duration::from_millis(1300)), "1.3s");
    }
}
