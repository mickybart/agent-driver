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

//! The [`Input`] contract: where work items come from (ADR-008).
//!
//! Today the only implementation is a folder scan (`adapters::folder_input`), but future
//! sources such as GitHub issues or Jira tickets implement the same trait. The trait is
//! deliberately file-agnostic and its method names must not collide with the ones of the
//! [`Output`](crate::contracts::output::Output) trait, so a single adapter can implement
//! both (like the folder adapter: poll tasks, then finalize them).

use std::io;

/// A unit of work provided by an [`Input`], intentionally file-agnostic: a task is an
/// opaque identifier plus its instruction content.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    /// Opaque identifier, stable while the task is in flight (e.g. a file name, an
    /// issue number). The output adapter uses it to locate the task's final resting place.
    pub id: String,

    /// The task instruction content (the prompt material).
    pub content: String,
}

/// Errors that can happen while polling an input.
#[derive(Debug, thiserror::Error)]
pub enum InputError {
    #[error("input not available: {0}")]
    Unavailable(String),

    #[error("cannot read from input: {0}")]
    Io(#[source] io::Error),
}

/// Abstraction over a source of work items: the core only ever polls for the next task,
/// it never knows where the task comes from.
pub trait Input {
    /// Poll for the next pending unit of work, re-checking the source on every call so
    /// newly available work is picked up.
    ///
    /// A task that has been polled stays out of the way of subsequent polls until it
    /// leaves the source (typically finalized through an [`Output`](crate::contracts::output::Output)).
    ///
    /// Returns `Ok(None)` when nothing is pending right now.
    fn poll(&mut self) -> Result<Option<Task>, InputError>;
}

/// Allow the runner to hold a boxed input selected from the config at startup.
impl<I: Input + ?Sized> Input for Box<I> {
    fn poll(&mut self) -> Result<Option<Task>, InputError> {
        (**self).poll()
    }
}
