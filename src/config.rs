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
        let content = format!(
            "quit = true\ninput_tasks = \"{}\"\n",
            tasks.display()
        );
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
}