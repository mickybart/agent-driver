//! `ClineAgent`: the reference [`Agent`] implementation running a configured command as a
//! separate process and waiting for its completion (ADR-003).

use std::io::{BufRead, Read};
use std::process::{Command, ExitStatus, Stdio};

use crate::config::AgentConfig;
use crate::core::{Agent, AgentError};

/// Runs the configured agent command (cline by default) in its own process.
pub struct ClineAgent {
    config: AgentConfig,
}

impl ClineAgent {
    pub fn new(config: AgentConfig) -> Self {
        Self { config }
    }

    /// Build the agent command, replacing the `{prompt}` placeholder in the args.
    fn build(&self, instruction: &str) -> Command {
        let args = self
            .config
            .args
            .iter()
            .map(|arg| arg.replace("{prompt}", instruction));
        let mut command = Command::new(&self.config.command);
        command.args(args);
        command
    }
}

impl Agent for ClineAgent {
    fn prepare(&self) -> Result<(), AgentError> {
        match &self.config.pre_setup_command {
            Some(script) => {
                // Run the pre-setup through a shell so users can write it like a terminal line.
                let status = Command::new("sh")
                    .arg("-c")
                    .arg(script)
                    .status()
                    .map_err(AgentError::Spawn)?;
                check_status(status, "agent pre-setup command")
            }
            None => Ok(()),
        }
    }

    fn run(&self, instruction: &str) -> Result<(), AgentError> {
        let mut command = self.build(instruction);
        if self.config.capture_output {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
            let mut child = command.spawn().map_err(AgentError::Spawn)?;

            // Drain stderr on its own thread so a full pipe cannot deadlock the agent.
            let stderr = child.stderr.take();
            let drain = stderr.map(|pipe| std::thread::spawn(move || echo_lines(pipe)));
            if let Some(stdout) = child.stdout.take() {
                echo_lines(stdout);
            }

            let status = child.wait().map_err(AgentError::Wait)?;
            if let Some(handle) = drain {
                let _ = handle.join();
            }
            check_status(status, &self.config.command)
        } else {
            let status = command.status().map_err(AgentError::Spawn)?;
            check_status(status, &self.config.command)
        }
    }
}

/// Log captured agent output line by line under the dedicated "agent" target (ADR-005).
fn echo_lines<R: Read>(reader: R) {
    for line in std::io::BufReader::new(reader).lines().map_while(Result::ok) {
        tracing::info!(target: "agent", "{line}");
    }
}

fn check_status(status: ExitStatus, command: &str) -> Result<(), AgentError> {
    if status.success() {
        Ok(())
    } else {
        Err(AgentError::NonZeroExit {
            command: command.to_string(),
            code: status.code(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn sh(args: &[&str]) -> AgentConfig {
        AgentConfig {
            command: "/bin/sh".to_string(),
            args: args.iter().map(|arg| (*arg).to_string()).collect(),
            capture_output: false,
            ..AgentConfig::default()
        }
    }

    #[test]
    fn successful_agent_exits_ok() {
        let agent = ClineAgent::new(sh(&["-c", "exit 0"]));
        assert!(agent.run("anything").is_ok());
    }

    #[test]
    fn failing_agent_reports_the_exit_code() {
        let agent = ClineAgent::new(sh(&["-c", "exit 3"]));
        let err = agent.run("anything").unwrap_err();
        assert!(
            matches!(err, AgentError::NonZeroExit { code: Some(3), .. }),
            "{err}"
        );
    }

    #[test]
    fn prompt_placeholder_is_replaced_in_args() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("received.txt");
        let config = AgentConfig {
            command: "/bin/sh".to_string(),
            args: vec![
                "-c".to_string(),
                format!("printf '%s' \"$0\" > {}", out.display()),
                "{prompt}".to_string(),
            ],
            capture_output: false,
            ..AgentConfig::default()
        };
        ClineAgent::new(config)
            .run("read instruction in @/tmp/task.md")
            .unwrap();
        assert_eq!(
            fs::read_to_string(out).unwrap(),
            "read instruction in @/tmp/task.md"
        );
    }

    #[test]
    fn prepare_runs_the_pre_setup_command() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("prepared");
        let config = AgentConfig {
            pre_setup_command: Some(format!("touch {}", marker.display())),
            ..AgentConfig::default()
        };
        ClineAgent::new(config).prepare().unwrap();
        assert!(marker.exists());
    }

    #[test]
    fn prepare_without_pre_setup_is_ok() {
        ClineAgent::new(AgentConfig::default()).prepare().unwrap();
    }

    #[test]
    fn failing_pre_setup_is_reported() {
        let config = AgentConfig {
            pre_setup_command: Some("exit 7".to_string()),
            ..AgentConfig::default()
        };
        let err = ClineAgent::new(config).prepare().unwrap_err();
        assert!(
            matches!(err, AgentError::NonZeroExit { code: Some(7), .. }),
            "{err}"
        );
    }
}
