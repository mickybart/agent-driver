//! The [`Agent`] contract: abstraction over an AI coding agent (ADR-003).

/// Errors that can happen while a task runs through the agent.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("cannot start agent process: {0}")]
    Spawn(#[source] std::io::Error),

    #[error("cannot wait for agent process: {0}")]
    Wait(#[source] std::io::Error),

    #[error("'{command}' exited with {code:?}")]
    NonZeroExit { command: String, code: Option<i32> },
}

/// Abstraction over an AI coding agent (ADR-003): the daemon core never talks to a specific
/// agent directly, it only uses this trait.
pub trait Agent {
    /// Start the agent, called when it is first selected: the initial agent at the first
    /// task, or a replacement when a task requests another one. Optional one-time setup
    /// happens here (e.g. agent authentication).
    fn start(&self) -> Result<(), AgentError> {
        Ok(())
    }

    /// Stop the agent when it is replaced by another one or when the program quits.
    /// Adapters without persistent state (like [`ClineAgent`](crate::adapters::cline_agent::ClineAgent))
    /// leave this empty.
    fn stop(&self) -> Result<(), AgentError> {
        Ok(())
    }

    /// Run `instruction` through the agent and wait for it to complete.
    fn run(&self, instruction: &str) -> Result<(), AgentError>;
}

/// Allow the runner to hold a boxed agent selected from the config at startup.
impl<A: Agent + ?Sized> Agent for Box<A> {
    fn start(&self) -> Result<(), AgentError> {
        (**self).start()
    }

    fn stop(&self) -> Result<(), AgentError> {
        (**self).stop()
    }

    fn run(&self, instruction: &str) -> Result<(), AgentError> {
        (**self).run(instruction)
    }
}
