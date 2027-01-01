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

//! The [`Sandbox`] contract: abstraction over an isolation environment (ADR-011).
//!
//! A sandbox runs the agent commands (and their pre-setup commands) inside an external
//! isolation solution — a container managed by a docker compatible runtime like podman or
//! docker — so the agent only gets the resources granted to the sandbox instead of the
//! full local ones. Using a sandbox is optional but encouraged; without one, the daemon
//! warns at startup that the agent has full access to the local resources.

/// Errors that can happen while running a command inside the sandbox.
#[derive(Debug, thiserror::Error)]
pub enum SandboxError {
    #[error("cannot connect to the sandbox: {0}")]
    Connect(#[source] Box<dyn std::error::Error + Send + Sync>),

    #[error("cannot execute the command in the sandbox: {0}")]
    Exec(#[source] Box<dyn std::error::Error + Send + Sync>),

    #[error("'{command}' exited with {code:?} inside the sandbox")]
    NonZeroExit { command: String, code: Option<i32> },
}

/// Abstraction over an isolation sandbox (ADR-011): agent adapters execute their commands
/// through this trait when a sandbox is configured, instead of running them directly on the
/// local machine. The container is expected to be already running; the sandbox never starts
/// or stops it.
#[async_trait::async_trait]
pub trait Sandbox: Send + Sync {
    /// Run `command` with `args` inside the sandbox and wait for its completion. The output
    /// is logged under the "agent" target like the local agent execution does: stderr always
    /// at error level, stdout only when `capture_stdout` is on.
    async fn exec(
        &self,
        command: &str,
        args: &[String],
        capture_stdout: bool,
    ) -> Result<(), SandboxError>;
}
