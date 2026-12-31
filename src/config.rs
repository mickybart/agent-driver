//! TOML configuration of the daemon, loaded from the file path given on the CLI.
//!
//! The main config selects the adapters to use (ADR-008): each contract (input, output,
//! agent) is given a [`AdapterSpec`] with a `kind` and an *opaque* `config` table. The
//! program does not know the schema of that table; the selected adapter maps it to its own
//! specialized struct at runtime (see [`AdapterSpec::deserialize`]).
//!
//! The input and output adapters are selected once at startup and cannot be changed during
//! runtime (ADR-010). The agent, on the other hand, can be overridden *per task*: a task
//! markdown can declare `agent-driver.agent: <name>` in a `---` header to run through another
//! agent. Named alternatives live in the `[agents.<name>]` sections of the config, each with
//! the same [`AdapterSpec`] shape as the default `[agent]` section.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::core::session::{SessionConfig, StoredSession};

/// Configuration loaded from the TOML config file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    /// Quit the daemon when no task is left instead of sleeping and waiting.
    #[serde(default)]
    pub quit: bool,

    /// Append the "verify the work" ending instruction to each task.
    #[serde(default = "default_true")]
    pub include_verify: bool,

    /// Append the "git commit the task" ending instruction to each task.
    #[serde(default = "default_true")]
    pub include_commit: bool,

    /// Keep and restore the agent session across tasks instead of starting each task in a new
    /// context (ADR-011). Default `false`: every task runs in a fresh context.
    #[serde(default)]
    pub keep_context: bool,

    /// Session to restore at the next run, merged from the session store at startup
    /// (ADR-011). Opaque to the core: stored and given back to the agent that reported it.
    #[serde(default)]
    pub previous_session: Option<StoredSession>,

    /// Adapter providing the work items (ADR-008).
    pub input: AdapterSpec,

    /// Adapter finalizing successfully processed tasks (ADR-008).
    pub output: AdapterSpec,

    /// Default agent adapter used when a task does not request a specific one (ADR-003).
    pub agent: AdapterSpec,

    /// Named agent adapters a task can select at runtime through its
    /// `agent-driver.agent` header (ADR-010). Optional: when empty, only the default agent
    /// exists and tasks cannot request another one.
    #[serde(default)]
    pub agents: BTreeMap<String, AdapterSpec>,
}

fn default_true() -> bool {
    true
}

/// Selection of an adapter plus its opaque configuration (ADR-008).
///
/// Every adapter needs different configuration (a folder scan needs a folder, a GitHub
/// issues adapter would need a repository and a token, ...). Instead of the main config
/// knowing every adapter schema, the `config` table is kept here as a raw TOML value and
/// the adapter deserializes it into its own specialized struct at runtime.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterSpec {
    /// Adapter kind to instantiate (e.g. `folder`, `cline`).
    pub kind: String,

    /// Adapter-specific configuration, mapped by the adapter itself at runtime.
    #[serde(default = "empty_table")]
    pub config: toml::Value,
}

fn empty_table() -> toml::Value {
    toml::Value::Table(toml::map::Map::new())
}

impl AdapterSpec {
    /// Map the opaque adapter config to the adapter's specialized struct.
    pub fn deserialize<T: DeserializeOwned>(&self) -> Result<T, toml::de::Error> {
        self.config.clone().try_into()
    }
}

impl AppConfig {
    /// Load and validate the configuration from the TOML file at `path`.
    pub fn load(path: &Path) -> Result<Self, LoadError> {
        let content = fs::read_to_string(path).map_err(LoadError::Read)?;
        let config: Self = toml::from_str(&content).map_err(LoadError::Parse)?;
        Ok(config)
    }

    /// Merge the session config fragment read from the session store into the main config.
    /// The stored fragment is loaded last, so when it carries a previous session it wins over
    /// what the main config declares — the layering the `config` crate would apply.
    pub fn merge_session(&mut self, stored: SessionConfig) {
        if stored.previous_session.is_some() {
            self.previous_session = stored.previous_session;
        }
    }
}

/// Errors that can happen while loading the configuration.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("cannot read config file: {0}")]
    Read(#[source] std::io::Error),

    #[error("invalid config content: {0}")]
    Parse(#[source] toml::de::Error),
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn write_config(dir: &Path, content: &str) -> std::path::PathBuf {
        let path = dir.join("config.toml");
        std::fs::write(&path, content).unwrap();
        path
    }

    const FULL_CONFIG: &str = "\
quit = true
include_verify = false

[input]
kind = \"folder\"
[input.config]
folder = \"./tasks\"

[output]
kind = \"folder\"
[output.config]
tasks = \"./tasks\"
completed = \"./completed\"

[agent]
kind = \"cline\"
[agent.config]
command = \"my-agent\"
";

    #[test]
    fn loads_full_config() {
        let dir = tempfile::tempdir().unwrap();
        let config = AppConfig::load(&write_config(dir.path(), FULL_CONFIG)).unwrap();

        assert!(config.quit);
        assert!(!config.include_verify);
        assert!(config.include_commit);
        assert_eq!(config.input.kind, "folder");
        assert_eq!(config.output.kind, "folder");
        assert_eq!(config.agent.kind, "cline");
    }

    #[test]
    fn quit_defaults_to_false_and_prompt_flags_default_to_true() {
        let dir = tempfile::tempdir().unwrap();
        let content = "\
[input]
kind = \"folder\"
[output]
kind = \"folder\"
[agent]
kind = \"cline\"
";
        let config = AppConfig::load(&write_config(dir.path(), content)).unwrap();
        assert!(!config.quit);
        assert!(config.include_verify && config.include_commit);
    }

    #[test]
    fn missing_adapter_section_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = AppConfig::load(&write_config(dir.path(), "quit = true\n")).unwrap_err();
        assert!(matches!(err, LoadError::Parse(_)), "{err}");
    }

    #[test]
    fn missing_adapter_kind_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let content = "\
[input]
[input.config]
folder = \"tasks\"
[output]
kind = \"folder\"
[agent]
kind = \"cline\"
";
        let err = AppConfig::load(&write_config(dir.path(), content)).unwrap_err();
        assert!(matches!(err, LoadError::Parse(_)), "{err}");
    }

    #[test]
    fn unknown_field_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        // A top-level unknown field: unknown fields *inside* an adapter section are not the
        // program's concern, they are reported when the adapter maps its own config.
        let content = format!("something = 3\n{FULL_CONFIG}");
        let err = AppConfig::load(&write_config(dir.path(), &content)).unwrap_err();
        assert!(matches!(err, LoadError::Parse(_)), "{err}");
    }

    #[test]
    fn agents_table_is_optional_and_maps_names_to_specs() {
        let dir = tempfile::tempdir().unwrap();
        let config = AppConfig::load(&write_config(dir.path(), FULL_CONFIG)).unwrap();
        assert!(config.agents.is_empty());

        let content = format!(
            "{FULL_CONFIG}\n\
             [agents.fast]\n\
             kind = \"cline\"\n\
             [agents.fast.config]\n\
             command = \"fast-agent\"\n\
             \n\
             [agents.thorough]\n\
             kind = \"cline\"\n\
             [agents.thorough.config]\n\
             command = \"slow-agent\"\n"
        );
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();
        assert_eq!(config.agents.len(), 2);
        assert_eq!(config.agents["fast"].kind, "cline");
        assert_eq!(
            config.agents["fast"]
                .deserialize::<crate::adapters::cline_agent::ClineAgentConfig>()
                .unwrap()
                .command,
            "fast-agent"
        );
        assert_eq!(config.agents["thorough"].kind, "cline");
    }

    #[test]
    fn missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = AppConfig::load(&dir.path().join("nope.toml")).unwrap_err();
        assert!(matches!(err, LoadError::Read(_)), "{err}");
    }

    #[test]
    fn keep_context_defaults_to_false_and_parses_when_set() {
        let dir = tempfile::tempdir().unwrap();
        let config = AppConfig::load(&write_config(dir.path(), FULL_CONFIG)).unwrap();
        assert!(!config.keep_context);
        assert!(config.previous_session.is_none());

        let content = format!("keep_context = true\n{FULL_CONFIG}");
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();
        assert!(config.keep_context);
    }

    #[test]
    fn previous_session_parses_from_the_session_fields() {
        let dir = tempfile::tempdir().unwrap();
        let content = format!(
            "{FULL_CONFIG}\n\
             [previous_session]\n\
             agent = \"default\"\n\
             id = \"sess-9\"\n"
        );
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();
        let stored = config.previous_session.unwrap();
        assert_eq!(stored.agent, "default");
        assert_eq!(stored.id, "sess-9");
    }

    #[test]
    fn stored_session_fragment_wins_over_the_main_config() {
        let dir = tempfile::tempdir().unwrap();
        let content = format!(
            "{FULL_CONFIG}\n\
             [previous_session]\n\
             agent = \"default\"\n\
             id = \"from-main\"\n"
        );
        let mut config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();

        // A stored fragment without a session changes nothing...
        config.merge_session(SessionConfig {
            previous_session: None,
        });
        assert_eq!(config.previous_session.as_ref().unwrap().id, "from-main");

        // ...while a stored fragment with a session wins (loaded last, like the config crate).
        config.merge_session(SessionConfig {
            previous_session: Some(StoredSession {
                agent: "default".to_string(),
                id: "from-store".to_string(),
            }),
        });
        assert_eq!(config.previous_session.unwrap().id, "from-store");
    }

    #[test]
    fn adapter_config_maps_to_a_specialized_struct() {
        let spec: AdapterSpec =
            toml::from_str("kind = \"folder\"\n[config]\nfolder = \"./tasks\"\n").unwrap();
        let folder: crate::adapters::folder_input::FolderInputConfig = spec.deserialize().unwrap();
        assert_eq!(folder.folder, "./tasks");
    }

    #[test]
    fn adapter_config_with_wrong_schema_is_an_error() {
        let spec: AdapterSpec = toml::from_str("kind = \"cline\"\n[config]\nnope = 1\n").unwrap();
        assert!(
            spec.deserialize::<crate::adapters::cline_agent::ClineAgentConfig>()
                .is_err()
        );

        // An absent config section maps to the adapter defaults instead.
        let empty: AdapterSpec = toml::from_str("kind = \"cline\"\n").unwrap();
        let config: crate::adapters::cline_agent::ClineAgentConfig = empty.deserialize().unwrap();
        assert_eq!(config.command, "cline");
    }
}
