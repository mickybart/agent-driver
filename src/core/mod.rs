//! Core task execution: the agent abstraction and the daemon runner.

pub mod agent;
pub mod prompt;
pub mod runner;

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
    /// Optional one-time setup run before the first task (e.g. agent authentication).
    fn prepare(&self) -> Result<(), AgentError> {
        Ok(())
    }

    /// Run `instruction` through the agent and wait for it to complete.
    fn run(&self, instruction: &str) -> Result<(), AgentError>;
}
