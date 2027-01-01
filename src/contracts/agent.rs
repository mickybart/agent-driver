// agent-driver
// Copyright (C) 2027 pygoscelis.org
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! The [`Agent`] contract: abstraction over an AI coding agent (ADR-003).
//!
//! The agent contract is async: implementations run agent processes through the tokio
//! async process API, so the daemon core never blocks the runtime on them.

/// Errors that can happen while a task runs through the agent.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("cannot start agent process: {0}")]
    Spawn(#[source] std::io::Error),

    #[error("cannot wait for agent process: {0}")]
    Wait(#[source] std::io::Error),

    #[error("'{command}' exited with {code:?}")]
    NonZeroExit { command: String, code: Option<i32> },

    /// The agent command runs through a sandbox (ADR-011) which failed to run it.
    #[error(transparent)]
    Sandbox(#[from] crate::contracts::sandbox::SandboxError),
}

/// Abstraction over an AI coding agent (ADR-003): the daemon core never talks to a specific
/// agent directly, it only uses this trait.
#[async_trait::async_trait]
pub trait Agent: Send + Sync {
    /// Start the agent, called when it is first selected: the initial agent at the first
    /// task, or a replacement when a task requests another one. Optional one-time setup
    /// happens here (e.g. agent authentication).
    async fn start(&self) -> Result<(), AgentError> {
        Ok(())
    }

    /// Stop the agent when it is replaced by another one or when the program quits.
    /// Adapters without persistent state (like [`ClineAgent`](crate::adapters::cline_agent::ClineAgent))
    /// leave this empty.
    async fn stop(&self) -> Result<(), AgentError> {
        Ok(())
    }

    /// Run `instruction` through the agent and wait for it to complete.
    async fn run(&self, instruction: &str) -> Result<(), AgentError>;
}

/// Allow the runner to hold a boxed agent selected from the config at startup.
#[async_trait::async_trait]
impl<A: Agent + ?Sized> Agent for Box<A> {
    async fn start(&self) -> Result<(), AgentError> {
        (**self).start().await
    }

    async fn stop(&self) -> Result<(), AgentError> {
        (**self).stop().await
    }

    async fn run(&self, instruction: &str) -> Result<(), AgentError> {
        (**self).run(instruction).await
    }
}
