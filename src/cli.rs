//! Command line interface: the only argument is the path of the TOML config file.

use std::path::PathBuf;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Daemon executing markdown task files sequentially through an AI coding agent."
)]
pub struct Cli {
    /// Path of the TOML configuration file.
    #[arg(short, long)]
    pub config: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_path_with_long_flag() {
        let cli = Cli::parse_from(["agent-driver", "--config", "/etc/agent-driver.toml"]);
        assert_eq!(cli.config, PathBuf::from("/etc/agent-driver.toml"));
    }

    #[test]
    fn parses_config_path_with_short_flag() {
        let cli = Cli::parse_from(["agent-driver", "-c", "config.toml"]);
        assert_eq!(cli.config, PathBuf::from("config.toml"));
    }

    #[test]
    fn missing_config_path_is_an_error() {
        assert!(Cli::try_parse_from(["agent-driver"]).is_err());
    }
}
