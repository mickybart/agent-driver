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

//! The `cline` agent adapter: the reference [`Agent`] implementation running a configured
//! command as a separate async process and waiting for its completion (ADR-003).
//!
//! When a sandbox is configured (ADR-011), the command and the pre-setup commands are
//! executed inside the sandbox container instead of as local processes; the output is
//! captured and logged the same way either way.

use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
// tokio's process types take/return the std ones for these (no tokio re-export).
use std::process::{ExitStatus, Stdio};

use serde::Deserialize;

use crate::contracts::agent::{Agent, AgentError};
use crate::contracts::sandbox::Sandbox;

/// Specialized configuration of the `cline` agent adapter, mapped from the opaque
/// `[agent.config]` section of the main config at startup.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClineAgentConfig {
    /// Agent executable to run (e.g. `cline`).
    #[serde(default = "default_agent_command")]
    pub command: String,

    /// Arguments passed to the agent; the placeholder `{prompt}` is replaced by the instruction.
    #[serde(default = "default_agent_args")]
    pub args: Vec<String>,

    /// Commands run in order before the first task (e.g. agent authentication).
    #[serde(default)]
    pub pre_setup_commands: Vec<PreSetupCommand>,

    /// Capture agent stdout and log it (instead of discarding it). The agent stderr is
    /// always captured and logged as errors, this flag only controls the stdout logging.
    #[serde(default = "default_true")]
    pub capture_stdout: bool,
}

/// One pre-setup entry, using the same shape as the agent's own `command`/`args`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreSetupCommand {
    /// Binary to run (e.g. `cline`).
    pub command: String,

    /// Arguments passed to the command.
    #[serde(default)]
    pub args: Vec<String>,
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

impl Default for ClineAgentConfig {
    fn default() -> Self {
        Self {
            command: default_agent_command(),
            args: default_agent_args(),
            pre_setup_commands: Vec::new(),
            capture_stdout: true,
        }
    }
}

/// Runs the configured agent command (cline by default) in its own process, or inside a
/// sandbox container when one is configured (ADR-011).
pub struct ClineAgent {
    config: ClineAgentConfig,
    /// Isolation sandbox executing the commands, if the main config enables one.
    sandbox: Option<Arc<dyn Sandbox>>,
}

impl ClineAgent {
    /// Build the agent running its commands directly on the local machine (no sandbox).
    #[cfg(test)]
    pub fn new(config: ClineAgentConfig) -> Self {
        Self::with_sandbox(config, None)
    }

    /// Build the agent running its commands through `sandbox` when one is given.
    pub fn with_sandbox(config: ClineAgentConfig, sandbox: Option<Arc<dyn Sandbox>>) -> Self {
        Self { config, sandbox }
    }

    /// The agent args with the `{prompt}` placeholder replaced by the instruction.
    fn resolved_args(&self, instruction: &str) -> Vec<String> {
        self.config
            .args
            .iter()
            .map(|arg| arg.replace("{prompt}", instruction))
            .collect()
    }
}

#[async_trait::async_trait]
impl Agent for ClineAgent {
    async fn start(&self) -> Result<(), AgentError> {
        // Run the pre-setup commands in order, stopping at the first failure: they prepare
        // the agent (e.g. authentication) before any task reaches it. Inside a sandbox they
        // run in the container too, with their output captured and logged (no inherited
        // stdio there), like the local execution.
        for entry in &self.config.pre_setup_commands {
            if let Some(sandbox) = &self.sandbox {
                sandbox
                    .exec(&entry.command, &entry.args, true)
                    .await
                    .map_err(AgentError::Sandbox)?;
                continue;
            }
            let status = Command::new(&entry.command)
                .args(&entry.args)
                .status()
                .await
                .map_err(AgentError::Spawn)?;
            check_status(status, &entry.command)?;
        }
        Ok(())
    }

    // ClineAgent keeps no state between tasks, so stopping it does nothing.
    async fn stop(&self) -> Result<(), AgentError> {
        Ok(())
    }

    async fn run(&self, instruction: &str) -> Result<(), AgentError> {
        let args = self.resolved_args(instruction);
        if let Some(sandbox) = &self.sandbox {
            // The sandbox executes the command inside the container and logs its output
            // under the "agent" target, honoring the same stdout capture flag.
            return sandbox
                .exec(&self.config.command, &args, self.config.capture_stdout)
                .await
                .map_err(AgentError::Sandbox);
        }

        let mut command = Command::new(&self.config.command);
        command.args(args);
        // The stderr is always captured so failures can be logged as errors; the stdout
        // is only captured when `capture_stdout` is on, otherwise it goes to /dev/null.
        command.stderr(Stdio::piped());
        if self.config.capture_stdout {
            command.stdout(Stdio::piped());
        } else {
            command.stdout(Stdio::null());
        }
        let mut child = command.spawn().map_err(AgentError::Spawn)?;

        // Drain each pipe on its own task so a full pipe cannot deadlock the agent; the
        // program blocks on the child wait while the tasks log the output.
        let stdout_drain = child
            .stdout
            .take()
            .map(|pipe| tokio::spawn(echo_stdout_lines(pipe)));
        let stderr_drain = child
            .stderr
            .take()
            .map(|pipe| tokio::spawn(echo_stderr_lines(pipe)));

        let status = child.wait().await.map_err(AgentError::Wait)?;
        for drain in [stdout_drain, stderr_drain].into_iter().flatten() {
            let _ = drain.await;
        }
        check_status(status, &self.config.command)
    }
}

/// Log captured agent stdout line by line under the dedicated "agent" target (ADR-005).
async fn echo_stdout_lines<R: tokio::io::AsyncRead + Unpin>(reader: R) {
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        tracing::info!(target: "agent", "{line}");
    }
}

/// Log captured agent stderr line by line at error level: the agent reports failures there.
async fn echo_stderr_lines<R: tokio::io::AsyncRead + Unpin>(reader: R) {
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        tracing::error!(target: "agent", "{line}");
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
    use std::sync::Mutex;

    use super::*;

    fn sh(args: &[&str]) -> ClineAgentConfig {
        ClineAgentConfig {
            command: "/bin/sh".to_string(),
            args: args.iter().map(|arg| (*arg).to_string()).collect(),
            capture_stdout: false,
            ..ClineAgentConfig::default()
        }
    }

    #[tokio::test]
    async fn successful_agent_exits_ok() {
        let agent = ClineAgent::new(sh(&["-c", "exit 0"]));
        assert!(agent.run("anything").await.is_ok());
    }

    #[tokio::test]
    async fn failing_agent_reports_the_exit_code() {
        let agent = ClineAgent::new(sh(&["-c", "exit 3"]));
        let err = agent.run("anything").await.unwrap_err();
        assert!(
            matches!(err, AgentError::NonZeroExit { code: Some(3), .. }),
            "{err}"
        );
    }

    #[tokio::test]
    async fn prompt_placeholder_is_replaced_in_args() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("received.txt");
        let config = ClineAgentConfig {
            command: "/bin/sh".to_string(),
            args: vec![
                "-c".to_string(),
                format!("printf '%s' \"$0\" > {}", out.display()),
                "{prompt}".to_string(),
            ],
            capture_stdout: false,
            ..ClineAgentConfig::default()
        };
        ClineAgent::new(config)
            .run("read instruction in @/tmp/task.md")
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(out).unwrap(),
            "read instruction in @/tmp/task.md"
        );
    }

    #[tokio::test]
    async fn start_runs_the_pre_setup_commands_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("prepared");
        let order = dir.path().join("order.txt");
        let config = ClineAgentConfig {
            pre_setup_commands: vec![
                PreSetupCommand {
                    command: "/bin/sh".to_string(),
                    args: vec![
                        "-c".to_string(),
                        format!("echo first >> {}", order.display()),
                    ],
                },
                PreSetupCommand {
                    command: "touch".to_string(),
                    args: vec![marker.display().to_string()],
                },
                PreSetupCommand {
                    command: "/bin/sh".to_string(),
                    args: vec![
                        "-c".to_string(),
                        format!("echo second >> {}", order.display()),
                    ],
                },
            ],
            ..ClineAgentConfig::default()
        };
        ClineAgent::new(config).start().await.unwrap();
        assert!(marker.exists());
        assert_eq!(
            fs::read_to_string(order).unwrap(),
            "first\nsecond\n",
            "pre-setup commands must run in list order"
        );
    }

    #[tokio::test]
    async fn start_without_pre_setup_commands_is_ok() {
        ClineAgent::new(ClineAgentConfig::default())
            .start()
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn stop_does_nothing() {
        ClineAgent::new(ClineAgentConfig::default())
            .stop()
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn failing_pre_setup_is_reported() {
        let config = ClineAgentConfig {
            pre_setup_commands: vec![PreSetupCommand {
                command: "/bin/sh".to_string(),
                args: vec!["-c".to_string(), "exit 7".to_string()],
            }],
            ..ClineAgentConfig::default()
        };
        let err = ClineAgent::new(config).start().await.unwrap_err();
        assert!(
            matches!(err, AgentError::NonZeroExit { code: Some(7), .. }),
            "{err}"
        );
    }

    #[test]
    fn config_defaults_to_cline() {
        let config = ClineAgentConfig::default();
        assert_eq!(config.command, "cline");
        assert_eq!(
            config.args,
            ["--thinking", "high", "{prompt}"].map(String::from)
        );
        assert!(config.capture_stdout);
        assert!(config.pre_setup_commands.is_empty());
    }

    /// Sandbox stub recording the commands it was asked to run, with a canned failure.
    #[derive(Clone)]
    struct MockSandbox {
        calls: Arc<Mutex<Vec<Vec<String>>>>,
        fail: bool,
    }

    impl MockSandbox {
        fn new() -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                fail: false,
            }
        }
    }

    #[async_trait::async_trait]
    impl crate::contracts::sandbox::Sandbox for MockSandbox {
        async fn exec(
            &self,
            command: &str,
            args: &[String],
            _capture_stdout: bool,
        ) -> Result<(), crate::contracts::sandbox::SandboxError> {
            let mut call = vec![command.to_string()];
            call.extend(args.iter().cloned());
            self.calls.lock().unwrap().push(call);
            if self.fail {
                return Err(crate::contracts::sandbox::SandboxError::NonZeroExit {
                    command: command.to_string(),
                    code: Some(5),
                });
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn with_a_sandbox_the_run_goes_through_the_sandbox() {
        let sandbox = MockSandbox::new();
        let calls = sandbox.calls.clone();
        let agent = ClineAgent::with_sandbox(sh(&["-c", "echo {prompt}"]), Some(Arc::new(sandbox)));
        agent.run("do the thing").await.unwrap();
        assert_eq!(
            *calls.lock().unwrap(),
            vec![vec!["/bin/sh", "-c", "echo do the thing"]]
        );
    }

    #[tokio::test]
    async fn sandbox_failures_are_reported_as_agent_errors() {
        let agent = ClineAgent::with_sandbox(
            sh(&["{prompt}"]),
            Some(Arc::new(MockSandbox {
                calls: Arc::new(Mutex::new(Vec::new())),
                fail: true,
            })),
        );
        let err = agent.run("anything").await.unwrap_err();
        assert!(
            matches!(
                err,
                AgentError::Sandbox(crate::contracts::sandbox::SandboxError::NonZeroExit {
                    code: Some(5),
                    ..
                })
            ),
            "{err}"
        );
    }

    #[tokio::test]
    async fn with_a_sandbox_the_pre_setup_commands_run_in_the_sandbox() {
        let sandbox = MockSandbox::new();
        let calls = sandbox.calls.clone();
        let config = ClineAgentConfig {
            pre_setup_commands: vec![PreSetupCommand {
                command: "login".to_string(),
                args: vec!["--token".to_string()],
            }],
            ..ClineAgentConfig::default()
        };
        ClineAgent::with_sandbox(config, Some(Arc::new(sandbox)))
            .start()
            .await
            .unwrap();
        assert_eq!(*calls.lock().unwrap(), vec![vec!["login", "--token"]]);
    }
}
