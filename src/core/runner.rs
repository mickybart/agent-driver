//! Daemon loop (see docs/architecture.md): pick tasks in order, run each through the agent,
//! archive completed tasks, then wait for new tasks or quit.

use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use tempfile::NamedTempFile;
use tracing::{error, info};

use crate::config::AppConfig;
use crate::core::prompt;
use crate::core::{Agent, AgentError};
use crate::input::{ScanError, TaskQueue};

/// How long the daemon sleeps when no task is pending (polling watch, ADR-002).
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Runs the daemon loop: tasks are processed sequentially through the given agent.
pub struct Runner<A: Agent> {
    agent: A,
    config: AppConfig,
    queue: TaskQueue,
}

impl<A: Agent> Runner<A> {
    pub fn new(agent: A, config: AppConfig) -> Result<Self, ScanError> {
        let queue = TaskQueue::scan(Path::new(&config.input_tasks))?;
        Ok(Self {
            agent,
            config,
            queue,
        })
    }

    /// Main daemon loop: process tasks until the folder is empty and we must quit,
    /// or until an agent or filesystem error stops the program (ADR-006).
    pub fn run_loop(&mut self) -> Result<(), RunnerError> {
        self.agent.prepare()?;
        let mut idle = false;
        loop {
            self.queue.refresh()?;
            match self.queue.pop_next() {
                Some(task) => {
                    if idle {
                        info!("new task detected");
                        idle = false;
                    }
                    self.process(&task)?;
                }
                None if self.config.quit => return Ok(()),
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

    /// Run one task through the agent and archive it on success, logging the lifecycle.
    fn process(&mut self, task: &Path) -> Result<(), RunnerError> {
        let name = task
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        info!(%name, "task started");
        let started = Instant::now();

        let result = self.run_task(task);
        match result {
            Ok(()) => {
                info!(
                    %name,
                    elapsed = format_duration(started.elapsed()),
                    "task finished"
                );
                Ok(())
            }
            Err(err) => {
                error!(
                    %name,
                    elapsed = format_duration(started.elapsed()),
                    "task failed: {err}"
                );
                Err(err)
            }
        }
    }

    /// Run one task: prompted copy, agent execution, archive.
    fn run_task(&self, task: &Path) -> Result<(), RunnerError> {
        let ending = prompt::ending_steps(&self.config.agent);
        let prompted = prompt::write_prompted_copy(task, &ending)?;
        let instruction = prompt::instruction_for(prompted.path());
        self.agent.run(&instruction)?;
        self.archive(task, prompted)?;
        Ok(())
    }

    /// Move the task and its prompted copy into the completed folder (ADR-007).
    fn archive(&self, task: &Path, prompted: NamedTempFile) -> Result<(), RunnerError> {
        let completed = Path::new(&self.config.completed_tasks);
        fs::create_dir_all(completed).map_err(RunnerError::Io)?;

        let stem = task.file_stem().unwrap_or_default().to_string_lossy();
        prompted
            .persist(completed.join(format!("{stem}-prompted.md")))
            .map_err(|err| RunnerError::Io(err.error))?;

        let name = task.file_name().unwrap_or_default();
        fs::rename(task, completed.join(name)).map_err(RunnerError::Io)?;
        Ok(())
    }
}

/// Errors that can stop the daemon loop.
#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    #[error(transparent)]
    Scan(#[from] ScanError),

    #[error(transparent)]
    Prompt(#[from] prompt::PromptError),

    #[error(transparent)]
    Agent(#[from] AgentError),

    #[error("cannot access the filesystem: {0}")]
    Io(#[from] std::io::Error),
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

    use crate::config::AgentConfig;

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

    fn config(dir: &Path, quit: bool, agent: AgentConfig) -> AppConfig {
        AppConfig {
            quit,
            input_tasks: dir.join("tasks").display().to_string(),
            completed_tasks: dir.join("completed").display().to_string(),
            agent,
        }
    }

    fn write_task(dir: &Path, name: &str, content: &str) {
        fs::create_dir_all(dir.join("tasks")).unwrap();
        fs::write(dir.join("tasks").join(name), content).unwrap();
    }

    #[test]
    fn tasks_run_in_order_and_are_archived() {
        let dir = tempfile::tempdir().unwrap();
        write_task(dir.path(), "001-first.md", "# first\n");
        write_task(dir.path(), "002-second.md", "# second\n");

        let agent = MockAgent::new();
        let seen = agent.instructions.clone();
        let mut runner = Runner::new(agent, config(dir.path(), true, Default::default())).unwrap();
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
    }

    #[test]
    fn prompted_copy_contains_task_and_ending_steps() {
        let dir = tempfile::tempdir().unwrap();
        write_task(dir.path(), "001-task.md", "# task\n");

        let agent = MockAgent::new();
        let mut runner = Runner::new(agent, config(dir.path(), true, Default::default())).unwrap();
        runner.run_loop().unwrap();

        let prompted =
            fs::read_to_string(dir.path().join("completed").join("001-task-prompted.md")).unwrap();
        assert!(prompted.starts_with("# task\n"));
        assert!(prompted.contains("## Verify"));
        assert!(prompted.contains("## Commit changes"));
    }

    #[test]
    fn ending_steps_can_be_disabled() {
        let dir = tempfile::tempdir().unwrap();
        write_task(dir.path(), "001-task.md", "# task\n");

        let agent_config = AgentConfig {
            include_verify: false,
            include_commit: false,
            ..Default::default()
        };
        let agent = MockAgent::new();
        let mut runner = Runner::new(agent, config(dir.path(), true, agent_config)).unwrap();
        runner.run_loop().unwrap();

        let prompted =
            fs::read_to_string(dir.path().join("completed").join("001-task-prompted.md")).unwrap();
        assert_eq!(prompted, "# task\n");
    }

    #[test]
    fn agent_error_stops_the_loop() {
        let dir = tempfile::tempdir().unwrap();
        write_task(dir.path(), "001-task.md", "# task\n");

        let agent = MockAgent::failing();
        let mut runner = Runner::new(agent, config(dir.path(), true, Default::default())).unwrap();
        let err = runner.run_loop().unwrap_err();
        assert!(matches!(err, RunnerError::Agent(_)), "{err}");

        // The failed task is not archived and stays in the input folder.
        assert!(dir.path().join("tasks").join("001-task.md").is_file());
    }

    #[test]
    fn empty_folder_quits_when_configured() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("tasks")).unwrap();

        let agent = MockAgent::new();
        let seen = agent.instructions.clone();
        let mut runner = Runner::new(agent, config(dir.path(), true, Default::default())).unwrap();
        runner.run_loop().unwrap();
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn durations_format_for_logs() {
        assert_eq!(format_duration(Duration::from_millis(420)), "420ms");
        assert_eq!(format_duration(Duration::from_millis(1300)), "1.3s");
    }
}
