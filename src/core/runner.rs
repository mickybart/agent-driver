//! Daemon loop (see docs/architecture.md): poll the input adapter for tasks, run each
//! through the agent adapter, finalize with the output adapter, then wait for new tasks
//! or quit.

use std::collections::BTreeMap;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use tracing::{error, info, warn};

use crate::contracts::agent::{Agent, AgentError, SessionHandle};
use crate::contracts::input::{Input, InputError, Task};
use crate::contracts::output::{Artifact, Output, OutputError};
use crate::core::session::{SessionStore, StoredSession};
use crate::core::{header, prompt};

/// How long the daemon sleeps when no task is pending (polling watch, ADR-002).
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Name under which the default agent is stored in the runner's agent registry.
const DEFAULT_AGENT: &str = "default";

/// Context request the runner makes on a freshly started agent (ADR-011).
enum ContextRequest {
    /// Start in a cleared (fresh) context.
    Clear,
    /// Restore the session stored by a previous run.
    Restore(SessionHandle),
    /// Nothing to request (`keep_context` but no session stored for this agent).
    None,
}

/// Runs the daemon loop: tasks from the [`Input`] are processed sequentially through the
/// selected [`Agent`] and finalized by the [`Output`] (ADR-010).
///
/// The default agent is started when the first task arrives; a task can request another
/// named agent through its `agent-driver.agent` header, in which case the current agent is
/// stopped and the requested one is started. Each agent is started at most once and reused
/// across tasks; the running agent is stopped when the loop ends.
///
/// Context policy (ADR-011): the session an agent reports after a task is stored (when a
/// [`SessionStore`] is configured) so it survives restarts. When an agent starts, its stored
/// session is restored if `keep_context` is set and it belongs to that agent; otherwise the
/// agent is asked for a cleared (fresh) context.
pub struct Runner<I, O> {
    /// Every available agent (the default under [`DEFAULT_AGENT`], plus the named ones),
    /// keyed by the name a task requests. Agents are kept here and started/stopped in place.
    agents: BTreeMap<String, Box<dyn Agent>>,
    /// Name of the agent currently started and running, if any.
    active_agent: Option<String>,
    input: I,
    output: O,
    quit: bool,
    ending: String,
    /// Keep and restore the agent session across tasks (ADR-011); default `false`: every
    /// task runs in a fresh context.
    keep_context: bool,
    /// Session stored by a previous run, to restore when the agent that reported it starts.
    pending_restore: Option<StoredSession>,
    /// Persistence making the session survive restarts of the daemon; `None` disables it.
    store: Option<SessionStore>,
}

impl<I: Input, O: Output> Runner<I, O> {
    /// Build the runner from the selected adapters and the daemon settings: `default_agent`
    /// runs the tasks that do not request a specific one, `named_agents` holds the alternatives
    /// a task can select by name, `quit` stops the loop when no task is left, `ending` holds
    /// the precomputed ending steps appended to each task prompt, and the context settings
    /// (ADR-011) drive the session restore/persistence described above.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        default_agent: Box<dyn Agent>,
        named_agents: BTreeMap<String, Box<dyn Agent>>,
        input: I,
        output: O,
        quit: bool,
        ending: String,
        keep_context: bool,
        previous_session: Option<StoredSession>,
        store: Option<SessionStore>,
    ) -> Self {
        let mut agents = named_agents;
        agents.insert(DEFAULT_AGENT.to_string(), default_agent);
        Self {
            agents,
            active_agent: None,
            input,
            output,
            quit,
            ending,
            keep_context,
            pending_restore: previous_session,
            store,
        }
    }

    /// Main daemon loop: process tasks until the input is empty and we must quit,
    /// or until an agent or adapter error stops the program (ADR-006).
    pub fn run_loop(&mut self) -> Result<(), RunnerError> {
        let mut idle = false;
        let result = self.loop_until_end(&mut idle);
        // Stop the running agent when we quit the program (ADR-010).
        self.stop_agent()?;
        result
    }

    fn loop_until_end(&mut self, idle: &mut bool) -> Result<(), RunnerError> {
        loop {
            match self.input.poll()? {
                Some(task) => {
                    if *idle {
                        info!("new task detected");
                        *idle = false;
                    }
                    self.process(&task)?;
                }
                None if self.quit => return Ok(()),
                None => {
                    if !*idle {
                        info!("no more tasks, waiting for new ones (quit = false)");
                        *idle = true;
                    }
                    sleep(POLL_INTERVAL);
                }
            }
        }
    }

    /// Stop the currently running agent, if any (ADR-010).
    fn stop_agent(&mut self) -> Result<(), RunnerError> {
        if let Some(name) = self.active_agent.take() {
            info!(agent = %name, "stopping the agent");
            if let Some(agent) = self.agents.get(&name) {
                agent.stop()?;
            }
        }
        Ok(())
    }

    /// Make sure the agent running for `task` is the one it asks for: a task without a header
    /// uses the default agent, a task with a header uses the named one. When the requested
    /// agent differs from the currently running one, the current agent is stopped and the
    /// requested one is started (each agent is started at most once, then reused).
    fn select_agent(&mut self, requested: Option<&str>) -> Result<(), RunnerError> {
        // A header may explicitly name the default agent; treat both as the default.
        let target = match requested {
            None | Some(DEFAULT_AGENT) => DEFAULT_AGENT.to_string(),
            Some(name) => name.to_string(),
        };
        if self.active_agent.as_deref() == Some(target.as_str()) {
            return Ok(()); // the requested agent is already running
        }

        // A different agent is requested: stop the current one, then start the new one.
        self.stop_agent()?;

        if !self.agents.contains_key(&target) {
            let known: Vec<String> = self.agents.keys().cloned().collect();
            return Err(RunnerError::UnknownAgent {
                name: target,
                known,
            });
        }
        info!(agent = %target, "starting the agent");
        // Decide the context request before borrowing the agent registry (ADR-011).
        let context = self.context_request(&target);
        if let Some(agent) = self.agents.get(&target) {
            agent.start()?;
            match context {
                ContextRequest::Clear => {
                    if let Err(err) = agent.clear_session() {
                        warn!(agent = %target, "cannot clear the agent context: {err}");
                    }
                }
                ContextRequest::Restore(handle) => match agent.restore_session(&handle) {
                    Ok(()) => info!(agent = %target, id = %handle, "restoring the stored session"),
                    Err(err) => warn!(
                        agent = %target,
                        "cannot restore the session: {err}; running in a fresh context"
                    ),
                },
                ContextRequest::None => {}
            }
        }
        self.active_agent = Some(target);
        Ok(())
    }

    /// Decide the context request for the agent `name` that is about to start (ADR-011):
    /// without `keep_context` every task runs in a fresh context; with it, the session stored
    /// by a previous run is restored when it belongs to that agent.
    fn context_request(&mut self, name: &str) -> ContextRequest {
        if !self.keep_context {
            return ContextRequest::Clear;
        }
        if self
            .pending_restore
            .as_ref()
            .is_some_and(|stored| stored.agent == name)
        {
            let stored = self.pending_restore.take().expect("checked above");
            ContextRequest::Restore(SessionHandle::new(stored.id))
        } else {
            // Nothing stored for this agent: it starts in a fresh context.
            ContextRequest::None
        }
    }

    /// The agent running for the current task, looked up by its active name.
    fn active_agent(&self) -> Result<&dyn Agent, RunnerError> {
        let name = self
            .active_agent
            .as_deref()
            .ok_or(RunnerError::NoAgentSelected)?;
        self.agents
            .get(name)
            .map(|agent| agent.as_ref())
            .ok_or(RunnerError::NoAgentSelected)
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

    /// Run one task: split its override header, select the agent it asks for, build the
    /// prompted copy (header dropped), run it through the agent, then finalize (ADR-010).
    fn run_task(&mut self, task: &Task) -> Result<(), RunnerError> {
        let parsed = header::split_header(&task.content);
        self.select_agent(parsed.agent.as_deref())?;

        let content = prompt::prompted_content(&parsed.content, &self.ending);
        let prompted = prompt::write_prompted_file(&task.id, &content)?;
        let instruction = prompt::instruction_for(prompted.path());
        self.active_agent()?.run(&instruction)?;
        self.remember_session();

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

    /// Store the session the active agent reported after a successful task, so the context
    /// survives restarts of the daemon (ADR-011). Persistence failures are logged, never fatal.
    fn remember_session(&self) {
        let Some(name) = self.active_agent.clone() else {
            return;
        };
        let Some(handle) = self.agents.get(&name).and_then(|agent| agent.session()) else {
            return; // the agent tracks no session
        };
        let Some(store) = &self.store else {
            return; // no persistence configured
        };
        let stored = StoredSession {
            agent: name.clone(),
            id: handle.id().to_string(),
        };
        match store.save(&stored) {
            Ok(()) => info!(agent = %name, id = %stored.id, "session stored for the next restore"),
            Err(err) => error!("cannot store the agent session: {err}"),
        }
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

    #[error("task requests the agent '{name}', which is not configured (known agents: {})", if !known.is_empty() { known.join(", ") } else { "none".to_string() })]
    UnknownAgent { name: String, known: Vec<String> },

    #[error("no agent is running to execute the task")]
    NoAgentSelected,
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

    /// Agent stub recording the instructions it received and its start/stop lifecycle
    /// (shared with the test via `Rc`).
    #[derive(Clone)]
    struct MockAgent {
        instructions: Rc<RefCell<Vec<String>>>,
        lifecycle: Rc<RefCell<Vec<&'static str>>>,
        /// Context requests the runner made on this agent (ADR-011), e.g. "clear" or
        /// "restore:sess-9".
        context_events: Rc<RefCell<Vec<String>>>,
        fail: bool,
        /// Session this agent reports after a run, if any.
        session: Option<String>,
        /// Fail `restore_session` to test the fresh-context fallback.
        restore_fails: bool,
    }

    impl MockAgent {
        fn new() -> Self {
            Self {
                instructions: Rc::new(RefCell::new(Vec::new())),
                lifecycle: Rc::new(RefCell::new(Vec::new())),
                context_events: Rc::new(RefCell::new(Vec::new())),
                fail: false,
                session: None,
                restore_fails: false,
            }
        }

        fn failing() -> Self {
            Self {
                fail: true,
                ..MockAgent::new()
            }
        }

        fn reporting_session(mut self, id: &str) -> Self {
            self.session = Some(id.to_string());
            self
        }

        fn restore_failing(mut self) -> Self {
            self.restore_fails = true;
            self
        }
    }

    impl Agent for MockAgent {
        fn start(&self) -> Result<(), AgentError> {
            self.lifecycle.borrow_mut().push("start");
            Ok(())
        }

        fn stop(&self) -> Result<(), AgentError> {
            self.lifecycle.borrow_mut().push("stop");
            Ok(())
        }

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

        fn session(&self) -> Option<SessionHandle> {
            self.session.as_deref().map(SessionHandle::new)
        }

        fn clear_session(&self) -> Result<(), AgentError> {
            self.context_events.borrow_mut().push("clear".to_string());
            Ok(())
        }

        fn restore_session(&self, session: &SessionHandle) -> Result<(), AgentError> {
            if self.restore_fails {
                return Err(AgentError::SessionRestoreUnsupported);
            }
            self.context_events
                .borrow_mut()
                .push(format!("restore:{}", session.id()));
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

    /// Build a runner over the given input/output with a single default agent and no named ones
    /// (fresh-context policy, no session persistence).
    fn runner<I: Input, O: Output>(
        default_agent: Box<MockAgent>,
        input: I,
        output: O,
        quit: bool,
        ending: String,
    ) -> Runner<I, O> {
        Runner::new(
            Box::new(default_agent) as Box<dyn Agent>,
            BTreeMap::new(),
            input,
            output,
            quit,
            ending,
            false,
            None,
            None,
        )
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

        let mut runner = runner(
            Box::new(agent),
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
        let mut runner = runner(
            Box::new(agent),
            input,
            output,
            true,
            prompt::ending_steps(true, true),
        );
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
        let mut runner = runner(
            Box::new(MockAgent::new()),
            input,
            output,
            true,
            String::new(),
        );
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
        let mut runner = runner(
            Box::new(MockAgent::failing()),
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

        let mut runner = runner(Box::new(agent), input, output, true, String::new());
        runner.run_loop().unwrap();
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn default_agent_starts_once_and_stops_on_quit() {
        let agent = MockAgent::new();
        let lifecycle = agent.lifecycle.clone();
        let (input, output) = (
            MockInput {
                tasks: vec![task("001.md"), task("002.md")],
            },
            MockOutput::default(),
        );

        let mut runner = runner(Box::new(agent), input, output, true, String::new());
        runner.run_loop().unwrap();

        // Started exactly once (on the first task) and stopped once when the program quits.
        assert_eq!(*lifecycle.borrow(), vec!["start", "stop"]);
    }

    #[test]
    fn a_task_header_selects_a_named_agent_and_drops_the_header() {
        let default = MockAgent::new();
        let default_seen = default.instructions.clone();
        let named = MockAgent::new();
        let named_seen = named.instructions.clone();

        let mut named_agents = BTreeMap::new();
        named_agents.insert("fast".to_string(), Box::new(named) as Box<dyn Agent>);

        let input = MockInput {
            tasks: vec![
                Task {
                    id: "001.md".into(),
                    content: "---\nagent-driver.agent: fast\n---\n\n# special\n".into(),
                },
                Task {
                    id: "002.md".into(),
                    content: "# plain\n".into(),
                },
            ],
        };
        let mut runner = Runner::new(
            Box::new(default) as Box<dyn Agent>,
            named_agents,
            input,
            MockOutput::default(),
            true,
            String::new(),
            false,
            None,
            None,
        );
        runner.run_loop().unwrap();

        // The task requesting "fast" ran through the named agent, the plain one through the default.
        assert_eq!(named_seen.borrow().len(), 1);
        assert_eq!(default_seen.borrow().len(), 1);
    }

    #[test]
    fn switching_to_another_agent_stops_the_current_one_and_starts_the_new() {
        let default = MockAgent::new();
        let default_lifecycle = default.lifecycle.clone();
        let named = MockAgent::new();
        let named_lifecycle = named.lifecycle.clone();

        let mut named_agents = BTreeMap::new();
        named_agents.insert("fast".to_string(), Box::new(named) as Box<dyn Agent>);

        let input = MockInput {
            tasks: vec![
                Task {
                    id: "001.md".into(),
                    content: "# default\n".into(),
                },
                Task {
                    id: "002.md".into(),
                    content: "---\nagent-driver.agent: fast\n---\n# fast\n".into(),
                },
            ],
        };
        let mut runner = Runner::new(
            Box::new(default) as Box<dyn Agent>,
            named_agents,
            input,
            MockOutput::default(),
            true,
            String::new(),
            false,
            None,
            None,
        );
        runner.run_loop().unwrap();

        // Default: started then stopped when swapped; named: started then stopped on quit.
        assert_eq!(*default_lifecycle.borrow(), vec!["start", "stop"]);
        assert_eq!(*named_lifecycle.borrow(), vec!["start", "stop"]);
    }

    #[test]
    fn requesting_an_unconfigured_agent_stops_the_loop() {
        let default = MockAgent::new();
        let default_lifecycle = default.lifecycle.clone();
        let input = MockInput {
            tasks: vec![Task {
                id: "001.md".into(),
                content: "---\nagent-driver.agent: nope\n---\n# x\n".into(),
            }],
        };
        let mut runner = runner(
            Box::new(default),
            input,
            MockOutput::default(),
            true,
            String::new(),
        );
        let err = runner.run_loop().unwrap_err();
        assert!(matches!(err, RunnerError::UnknownAgent { .. }), "{err}");
        // The default agent was never started (the first task requested an unknown one).
        assert!(
            default_lifecycle.borrow().is_empty(),
            "{:?}",
            default_lifecycle.borrow()
        );
    }

    #[test]
    fn prompted_copy_drops_the_agent_header() {
        let dir = tempfile::tempdir().unwrap();
        write_task(
            dir.path(),
            "001-task.md",
            "---\nagent-driver.agent: default\n---\n\n# real task\n",
        );
        let (input, output) = folder_adapters(dir.path());
        let mut runner = runner(
            Box::new(MockAgent::new()),
            input,
            output,
            true,
            String::new(),
        );
        runner.run_loop().unwrap();

        let prompted =
            fs::read_to_string(dir.path().join("completed").join("001-task-prompted.md")).unwrap();
        assert!(!prompted.contains("agent-driver.agent"), "{prompted}");
        assert!(prompted.contains("# real task"), "{prompted}");
    }

    #[test]
    fn durations_format_for_logs() {
        assert_eq!(format_duration(Duration::from_millis(420)), "420ms");
        assert_eq!(format_duration(Duration::from_millis(1300)), "1.3s");
    }

    #[test]
    fn fresh_context_asks_the_started_agent_to_clear() {
        let agent = MockAgent::new();
        let events = agent.context_events.clone();
        let mut runner = runner(
            Box::new(agent),
            MockInput {
                tasks: vec![task("001.md")],
            },
            MockOutput::default(),
            true,
            String::new(),
        );
        runner.run_loop().unwrap();

        // Default policy (keep_context = false): the agent is asked for a fresh context.
        assert_eq!(*events.borrow(), vec!["clear"]);
    }

    #[test]
    fn reported_session_is_stored_after_every_task() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::new(dir.path().join("session.toml"));
        let agent = MockAgent::new().reporting_session("sess-1");

        let mut runner = Runner::new(
            Box::new(agent) as Box<dyn Agent>,
            BTreeMap::new(),
            MockInput {
                tasks: vec![task("001.md"), task("002.md")],
            },
            MockOutput::default(),
            true,
            String::new(),
            false,
            None,
            Some(store.clone()),
        );
        runner.run_loop().unwrap();

        let stored = store.load().unwrap().previous_session.unwrap();
        assert_eq!(stored.agent, "default");
        assert_eq!(stored.id, "sess-1");
    }

    #[test]
    fn keep_context_restores_the_stored_session() {
        let agent = MockAgent::new();
        let events = agent.context_events.clone();
        let previous = StoredSession {
            agent: "default".to_string(),
            id: "sess-9".to_string(),
        };
        let mut runner = Runner::new(
            Box::new(agent) as Box<dyn Agent>,
            BTreeMap::new(),
            MockInput {
                tasks: vec![task("001.md")],
            },
            MockOutput::default(),
            true,
            String::new(),
            true,
            Some(previous),
            None,
        );
        runner.run_loop().unwrap();

        assert_eq!(*events.borrow(), vec!["restore:sess-9"]);
    }

    #[test]
    fn stored_session_of_another_agent_is_not_restored() {
        let agent = MockAgent::new();
        let events = agent.context_events.clone();
        let previous = StoredSession {
            agent: "fast".to_string(),
            id: "sess-9".to_string(),
        };
        let mut runner = Runner::new(
            Box::new(agent) as Box<dyn Agent>,
            BTreeMap::new(),
            MockInput {
                tasks: vec![task("001.md")],
            },
            MockOutput::default(),
            true,
            String::new(),
            true,
            Some(previous),
            None,
        );
        runner.run_loop().unwrap();

        // The stored session belongs to another agent: nothing is restored or cleared.
        assert!(events.borrow().is_empty());
    }

    #[test]
    fn restore_failure_falls_back_to_a_fresh_context() {
        let agent = MockAgent::new().restore_failing();
        let previous = StoredSession {
            agent: "default".to_string(),
            id: "sess-9".to_string(),
        };
        let mut runner = Runner::new(
            Box::new(agent) as Box<dyn Agent>,
            BTreeMap::new(),
            MockInput {
                tasks: vec![task("001.md")],
            },
            MockOutput::default(),
            true,
            String::new(),
            true,
            Some(previous),
            None,
        );
        // A failing restore is logged, the task still runs in a fresh context.
        runner.run_loop().unwrap();
    }
}
