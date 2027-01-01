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

//! Logging setup: tracing controlled by RUST_LOG, defaulting to info (ADR-005).

use tracing_subscriber::EnvFilter;

/// Log level used when RUST_LOG is not set.
pub const DEFAULT_LOG_LEVEL: &str = "info";

/// Initialize the logging subscriber; call once at program start.
pub fn init() {
    tracing_subscriber::fmt()
        .with_env_filter(filter(std::env::var("RUST_LOG").ok()))
        .with_writer(std::io::stderr)
        .init();
}

/// Build the env filter from the optional RUST_LOG value, falling back to the default level.
fn filter(rust_log: Option<String>) -> EnvFilter {
    match rust_log {
        Some(filter) if !filter.trim().is_empty() => EnvFilter::new(filter),
        _ => EnvFilter::new(DEFAULT_LOG_LEVEL),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_level_is_used_when_rust_log_is_unset() {
        assert_eq!(filter(None).to_string(), DEFAULT_LOG_LEVEL);
        assert_eq!(filter(Some("".to_string())).to_string(), DEFAULT_LOG_LEVEL);
    }

    #[test]
    fn rust_log_is_used_when_set() {
        let filter = filter(Some("debug,agent=trace".to_string()));
        let spec = filter.to_string();
        assert!(
            spec.contains("debug") && spec.contains("agent=trace"),
            "{spec}"
        );
    }
}
