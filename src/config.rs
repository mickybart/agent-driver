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

    /// Warn at startup when no sandbox is enabled: the agent then runs directly on the
    /// machine with full access to the local resources. Set to `false` when the program
    /// already runs isolated (e.g. inside a container) to silence the warning.
    #[serde(default = "default_true")]
    pub warn_unsandboxed: bool,

    /// Sandbox isolation executing the agent commands (ADR-011): optional but highly
    /// encouraged. Its presence enables the sandbox; without it the agents run directly.
    #[serde(default)]
    pub sandbox: Option<SandboxSpec>,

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

/// Selection of a sandbox solution plus its opaque configuration (ADR-011): same shape as
/// [`AdapterSpec`] (a `kind` and an opaque `config` table), because the sandbox is itself
/// selected by kind (only docker compatible runtimes for now) and configured by its own
/// adapter at runtime.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxSpec {
    /// Sandbox solution to instantiate (e.g. `docker` for docker/podman compatible ones).
    pub kind: String,

    /// Sandbox-specific configuration, mapped by the sandbox adapter itself at runtime.
    #[serde(default = "empty_table")]
    pub config: toml::Value,
}

impl SandboxSpec {
    /// Map the opaque sandbox config to the sandbox adapter's specialized struct.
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
    fn sandbox_is_absent_and_warning_is_on_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let config = AppConfig::load(&write_config(dir.path(), FULL_CONFIG)).unwrap();
        assert!(config.sandbox.is_none());
        assert!(config.warn_unsandboxed);
    }

    #[test]
    fn sandbox_section_maps_kind_and_opaque_config() {
        let dir = tempfile::tempdir().unwrap();
        let content = "\
warn_unsandboxed = false

[sandbox]
kind = \"docker\"
[sandbox.config]
container = \"abc123\"
socket = \"unix:///run/user/1000/podman/podman.sock\"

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
";
        let config = AppConfig::load(&write_config(dir.path(), content)).unwrap();
        assert!(!config.warn_unsandboxed);
        let sandbox = config.sandbox.unwrap();
        assert_eq!(sandbox.kind, "docker");
        let docker = sandbox
            .deserialize::<crate::adapters::docker_sandbox::DockerSandboxConfig>()
            .unwrap();
        assert_eq!(docker.container, "abc123");
        assert_eq!(docker.socket, "unix:///run/user/1000/podman/podman.sock");
        assert!(docker.ssh.is_none());
    }

    #[test]
    fn sandbox_unknown_kind_is_kepped_and_rejected_at_build_time() {
        // The main config stays kind-agnostic: an unknown sandbox kind only fails when the
        // sandbox is built, not when the config is parsed.
        let dir = tempfile::tempdir().unwrap();
        let content = "\
[sandbox]
kind = \"garden\"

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
";
        let config = AppConfig::load(&write_config(dir.path(), content)).unwrap();
        assert_eq!(config.sandbox.unwrap().kind, "garden");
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
