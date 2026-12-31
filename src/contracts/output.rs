//! The [`Output`] contract: what happens when a task finished successfully (ADR-008).
//!
//! The folder implementation moves the task file into a *completed* folder (what the
//! runner used to call `archive`), while alternative implementations could for instance
//! close a GitHub issue or move a Jira ticket. Like [`Input`](crate::contracts::input::Input),
//! the trait is file-agnostic and its method names must not collide, so one adapter can
//! implement both sides.

use std::io;

use crate::contracts::input::Task;

/// Extra material produced while processing a task (e.g. the prompted copy of the task),
/// that the output adapter can store alongside the finalized task.
#[derive(Debug, Clone, PartialEq)]
pub struct Artifact {
    /// Suggested name under which the output stores the artifact.
    pub name: String,

    /// The artifact content.
    pub content: String,
}

/// Errors that can happen while finalizing a task through an output.
#[derive(Debug, thiserror::Error)]
pub enum OutputError {
    #[error("cannot write to output: {0}")]
    Io(#[source] io::Error),
}

/// Abstraction over the end-of-task side effects: the core calls [`finalize`](Output::finalize)
/// only after the task's instructions ran successfully.
pub trait Output {
    /// Finalize a successfully processed task: record its result and make it leave the
    /// pending state (e.g. move the task file away so it is not picked up again).
    fn finalize(&mut self, task: &Task, artifacts: &[Artifact]) -> Result<(), OutputError>;
}

/// Allow the runner to hold a boxed output selected from the config at startup.
impl<O: Output + ?Sized> Output for Box<O> {
    fn finalize(&mut self, task: &Task, artifacts: &[Artifact]) -> Result<(), OutputError> {
        (**self).finalize(task, artifacts)
    }
}
