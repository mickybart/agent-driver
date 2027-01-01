//! Contract definitions (ADR-008): the stable interfaces the daemon core relies on.
//!
//! Every trait the core uses is defined here, while the concrete implementations live in
//! the [`adapters`](crate::adapters) module. This keeps the definitions separate from the
//! supported implementations: new adapters (GitHub issues, Jira tickets, other agents) can
//! be added without touching the core.

pub mod agent;
pub mod input;
pub mod output;
pub mod sandbox;
