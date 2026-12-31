//! The [`Agent`] contract: abstraction over an AI coding agent (ADR-003).
//!
//! Context handling (ADR-011): after a task an agent can report the session it ran in with
//! [`Agent::session`]. The core persists that opaque [`SessionHandle`] and, when the global
//! config asks to keep the context, hands it back with [`Agent::restore_session`]; otherwise
//! it requests a cleared context with [`Agent::clear_session`].

use std::fmt;

/// Opaque handle to an agent session (ADR-011): the core stores it after a task and gives it
/// back to an agent to restore its context, but never interprets its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHandle(String);

impl SessionHandle {
    /// Wrap the session id an agent reported (e.g. a cline session id).
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The opaque session id, kept as a plain string only so the core can persist it.
    pub fn id(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Errors that can happen while a task runs through the agent.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("cannot start agent process: {0}")]
    Spawn(#[source] std::io::Error),

    #[error("cannot wait for agent process: {0}")]
    Wait(#[source] std::io::Error),

    #[error("'{command}' exited with {code:?}")]
    NonZeroExit { command: String, code: Option<i32> },

    #[error("the agent does not support restoring a session")]
    SessionRestoreUnsupported,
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

    /// Session the agent ran its last task in, if it tracks one (ADR-011). The core persists
    /// this handle and can give it back later with [`Agent::restore_session`]. Default: the
    /// agent tracks no session, so there is nothing to restore.
    fn session(&self) -> Option<SessionHandle> {
        None
    }

    /// Request that the agent uses a cleared (fresh) context for its next tasks. The runner
    /// calls this when an agent starts and the global config does not ask to keep the context
    /// (each task runs in a new context by default).
    fn clear_session(&self) -> Result<(), AgentError> {
        Ok(())
    }

    /// Request that the agent restores `session` for its next tasks instead of starting a new
    /// context. Agents that cannot restore a session keep this default erroring implementation.
    fn restore_session(&self, session: &SessionHandle) -> Result<(), AgentError> {
        let _ = session;
        Err(AgentError::SessionRestoreUnsupported)
    }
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

    fn session(&self) -> Option<SessionHandle> {
        (**self).session()
    }

    fn clear_session(&self) -> Result<(), AgentError> {
        (**self).clear_session()
    }

    fn restore_session(&self, session: &SessionHandle) -> Result<(), AgentError> {
        (**self).restore_session(session)
    }
}
