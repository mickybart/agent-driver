//! Persisting the agent session so a kept context survives restarts of the daemon (ADR-011).
//!
//! The session to restore is stored after every successful task as a small TOML file in
//! `$HOME/.config/agent-driver/` — the *config* directory rather than the cache one, because
//! this state must survive restarts and is user-level program state. At startup the file is
//! read as a config fragment ([`SessionConfig`], the same shape as the main config's session
//! fields) and merged into the [`AppConfig`](crate::config::AppConfig), the way the `config`
//! crate merges layered sources: the stored fragment is loaded last, so it wins.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::Serialize;

/// The session to restore: opaque to the core, only persisted and handed back to the agent
/// that reported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredSession {
    /// Name of the agent that reported the session, so it is only restored for that agent.
    pub agent: String,

    /// Opaque session id the agent reported (e.g. a cline session id).
    pub id: String,
}

/// Session config fragment stored in the session file: same field shape as the main config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionConfig {
    /// Session to restore at the next run, when the previous run reported one.
    #[serde(default)]
    pub previous_session: Option<StoredSession>,
}

/// The TOML file persisting the session to restore across restarts of the daemon.
#[derive(Debug, Clone)]
pub struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    /// Store at the default location: `$HOME/.config/agent-driver/session.toml`. `None` when
    /// `$HOME` is unset, in which case the daemon runs without session persistence.
    pub fn from_env() -> Option<Self> {
        let home = std::env::var_os("HOME")?;
        Some(Self::new(
            Path::new(&home)
                .join(".config")
                .join("agent-driver")
                .join("session.toml"),
        ))
    }

    /// Store backed by the TOML file at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Path of the backing TOML file.
    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load the stored session config, `None` when the file is missing or unusable: a broken
    /// store is logged and ignored so it cannot prevent the daemon from starting.
    pub fn load(&self) -> Option<SessionConfig> {
        let content = match fs::read_to_string(&self.path) {
            Ok(content) => content,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return None,
            Err(err) => {
                tracing::warn!(
                    "cannot read the session store {0}: {err}",
                    self.path.display()
                );
                return None;
            }
        };
        match toml::from_str(&content) {
            Ok(config) => Some(config),
            Err(err) => {
                tracing::warn!(
                    "ignoring the invalid session store {0}: {err}",
                    self.path.display()
                );
                None
            }
        }
    }

    /// Persist `session` as the session to restore at the next run.
    pub fn save(&self, session: &StoredSession) -> Result<(), SessionError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|source| SessionError::Write {
                source: Box::new(source),
            })?;
        }
        let config = SessionConfig {
            previous_session: Some(session.clone()),
        };
        let content = toml::to_string(&config).map_err(|source| SessionError::Write {
            source: Box::new(source),
        })?;
        fs::write(&self.path, content).map_err(|source| SessionError::Write {
            source: Box::new(source),
        })
    }
}

/// Errors that can happen while persisting the session to restore.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("cannot store the session to restore: {source}")]
    Write {
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str) -> StoredSession {
        StoredSession {
            agent: "default".to_string(),
            id: id.to_string(),
        }
    }

    #[test]
    fn saved_session_is_loaded_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::new(dir.path().join("nested").join("session.toml"));
        store.save(&session("sess-42")).unwrap();

        let loaded = store.load().unwrap().previous_session.unwrap();
        assert_eq!(loaded, session("sess-42"));
        // The stored file carries the `previous_session` field of the config fragment.
        let content = fs::read_to_string(store.path()).unwrap();
        assert!(content.contains("previous_session"), "{content}");
        assert!(content.contains("sess-42"), "{content}");
    }

    #[test]
    fn missing_store_reports_no_session() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::new(dir.path().join("session.toml"));
        assert!(store.load().is_none());
    }

    #[test]
    fn invalid_store_reports_no_session() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::new(dir.path().join("session.toml"));
        fs::write(store.path(), "not = [valid toml").unwrap();
        assert!(store.load().is_none());
    }

    #[test]
    fn store_without_previous_session_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::new(dir.path().join("session.toml"));
        fs::write(store.path(), "").unwrap();
        let config = store.load().unwrap();
        assert!(config.previous_session.is_none());
    }
}
