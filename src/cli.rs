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
