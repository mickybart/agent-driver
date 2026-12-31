//! TOML configuration of the daemon, loaded from the file path given on the CLI.

use std::path::Path;

use serde::Deserialize;

/// Configuration loaded from the TOML config file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    /// Quit the daemon when no task is left instead of sleeping and waiting.
    #[serde(default)]
    pub quit: bool,

    /// Folder scanned for `*.md` task files, executed in numeric order.
    pub input_tasks: String,

    /// Folder where completed tasks are moved.
    #[serde(default = "default_completed_tasks")]
    pub completed_tasks: String,

    /// How tasks are handed to the agent (ADR-003).
    #[serde(default)]
    pub agent: AgentConfig,
}

fn default_completed_tasks() -> String {
    "completed".to_string()
}

/// Agent-specific configuration: which process runs a task and how its prompt is built.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentConfig {
    /// Agent executable to run (e.g. `cline`).
    #[serde(default = "default_agent_command")]
    pub command: String,

    /// Arguments passed to the agent; the placeholder `{prompt}` is replaced by the instruction.
    #[serde(default = "default_agent_args")]
    pub args: Vec<String>,

    /// Optional shell command run once before the first task (e.g. agent authentication).
    pub pre_setup_command: Option<String>,

    /// Append the "verify the work" ending instruction to each task.
    #[serde(default = "default_true")]
    pub include_verify: bool,

    /// Append the "git commit the task" ending instruction to each task.
    #[serde(default = "default_true")]
    pub include_commit: bool,

    /// Capture agent output and log it (instead of passing it through to the terminal).
    #[serde(default = "default_true")]
    pub capture_output: bool,
}

fn default_true() -> bool {
    true
}

fn default_agent_command() -> String {
    "cline".to_string()
}

fn default_agent_args() -> Vec<String> {
    ["--thinking", "high", "{prompt}"]
        .iter()
        .map(|arg| (*arg).to_string())
        .collect()
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            command: default_agent_command(),
            args: default_agent_args(),
            pre_setup_command: None,
            include_verify: true,
            include_commit: true,
            capture_output: true,
        }
    }
}

impl AppConfig {
    /// Load and validate the configuration from the TOML file at `path`.
    pub fn load(path: &Path) -> Result<Self, LoadError> {
        let settings = config::Config::builder()
            .add_source(config::File::from(path).format(config::FileFormat::Toml))
            .build()
            .map_err(LoadError::Build)?;
        let config: Self = settings.try_deserialize().map_err(LoadError::Deserialize)?;
        config.validate()?;
        Ok(config)
    }

    /// Check that the configuration makes sense to run the daemon with.
    fn validate(&self) -> Result<(), LoadError> {
        let folder = Path::new(&self.input_tasks);
        if !folder.is_dir() {
            return Err(LoadError::MissingFolder(self.input_tasks.clone()));
        }
        Ok(())
    }
}

/// Errors that can happen while loading the configuration.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("cannot read config file: {0}")]
    Build(#[source] config::ConfigError),

    #[error("invalid config content: {0}")]
    Deserialize(#[source] config::ConfigError),

    #[error("input_tasks folder '{0}' does not exist or is not a folder")]
    MissingFolder(String),
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    fn write_config(dir: &Path, content: &str) -> std::path::PathBuf {
        let path = dir.join("config.toml");
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn loads_full_config() {
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("tasks");
        fs::create_dir(&tasks).unwrap();
        let content = format!("quit = true\ninput_tasks = \"{}\"\n", tasks.display());
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();
        assert!(config.quit);
        assert_eq!(config.input_tasks, tasks.display().to_string());
    }

    #[test]
    fn quit_defaults_to_false() {
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("tasks");
        fs::create_dir(&tasks).unwrap();
        let content = format!("input_tasks = \"{}\"\n", tasks.display());
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();
        assert!(!config.quit);
    }

    #[test]
    fn missing_input_tasks_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let content = "input_tasks = \"./does-not-exist\"\n".to_string();
        let err = AppConfig::load(&write_config(dir.path(), &content)).unwrap_err();
        assert!(matches!(err, LoadError::MissingFolder(_)), "{err}");
    }

    #[test]
    fn missing_required_field_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = AppConfig::load(&write_config(dir.path(), "quit = true\n")).unwrap_err();
        assert!(matches!(err, LoadError::Deserialize(_)), "{err}");
    }

    #[test]
    fn unknown_field_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let content = "quit = true\ninput_tasks = \"tasks\"\nsomething = 3\n";
        let err = AppConfig::load(&write_config(dir.path(), content)).unwrap_err();
        assert!(matches!(err, LoadError::Deserialize(_)), "{err}");
    }

    #[test]
    fn missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = AppConfig::load(&dir.path().join("nope.toml")).unwrap_err();
        assert!(matches!(err, LoadError::Build(_)), "{err}");
    }

    #[test]
    fn agent_config_defaults_to_cline() {
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("tasks");
        fs::create_dir(&tasks).unwrap();
        let content = format!("input_tasks = \"{}\"\n", tasks.display());
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();

        assert_eq!(config.completed_tasks, "completed");
        assert_eq!(config.agent, AgentConfig::default());
        assert_eq!(config.agent.command, "cline");
        assert_eq!(
            config.agent.args,
            ["--thinking", "high", "{prompt}"].map(String::from)
        );
        assert!(config.agent.include_verify && config.agent.include_commit);
        assert!(config.agent.capture_output);
        assert_eq!(config.agent.pre_setup_command, None);
    }

    #[test]
    fn agent_section_is_loaded_from_toml() {
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("tasks");
        fs::create_dir(&tasks).unwrap();
        let content = format!(
            "input_tasks = \"{}\"\ncompleted_tasks = \"done\"\n\n[agent]\ncommand = \"my-agent\"\nargs = [\"run\", \"{{prompt}}\"]\npre_setup_command = \"agent auth\"\ninclude_verify = false\ninclude_commit = false\ncapture_output = false\n",
            tasks.display()
        );
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();

        assert_eq!(config.completed_tasks, "done");
        assert_eq!(config.agent.command, "my-agent");
        assert_eq!(config.agent.args, ["run", "{prompt}"].map(String::from));
        assert_eq!(
            config.agent.pre_setup_command.as_deref(),
            Some("agent auth")
        );
        assert!(!config.agent.include_verify);
        assert!(!config.agent.include_commit);
        assert!(!config.agent.capture_output);
    }

    #[test]
    fn partial_agent_section_uses_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("tasks");
        fs::create_dir(&tasks).unwrap();
        let content = format!(
            "input_tasks = \"{}\"\n\n[agent]\ncommand = \"cline\"\n",
            tasks.display()
        );
        let config = AppConfig::load(&write_config(dir.path(), &content)).unwrap();

        assert_eq!(config.agent.args, default_agent_args());
        assert!(config.agent.include_verify);
        assert!(config.agent.include_commit);
        assert!(config.agent.capture_output);
    }

    #[test]
    fn unknown_agent_field_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let content = "[agent]\ncommand = \"cline\"\nnope = 1\n";
        let err = AppConfig::load(&write_config(dir.path(), content)).unwrap_err();
        assert!(matches!(err, LoadError::Deserialize(_)), "{err}");
    }
}
