//! Core task execution: the daemon runner and the prompt building.
//!
//! The core only depends on the [`contracts`](crate::contracts) (input, output, agent);
//! the concrete adapters are selected at startup and handed over to the runner.

pub mod header;
pub mod prompt;
pub mod runner;
pub mod session;
