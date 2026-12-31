//! The `cline` agent adapter: the reference [`Agent`] implementation running a configured
//! command as a separate process and waiting for its completion (ADR-003).
//!
//! Context handling (ADR-011): when the output is captured, the session id cline reports in
//! its session summary (`ID <id>`, fallback the `Continue ... --id <id>` line) is remembered
//! and exposed with [`Agent::session`]. Restoring a session runs the agent with the dedicated
//! `restore_args` template, where the `{session}` placeholder receives the session id.

use std::io::{BufRead, Read};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Mutex;

use serde::Deserialize;

use crate::contracts::agent::{Agent, AgentError, SessionHandle};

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

    /// Arguments used when a session is being restored (ADR-011); the `{session}` placeholder
    /// is replaced by the session id to restore and `{prompt}` by the instruction.
    #[serde(default = "default_restore_args")]
    pub restore_args: Vec<String>,

    /// Optional shell command run once before the first task (e.g. agent authentication).
    pub pre_setup_command: Option<String>,

    /// Capture agent output and log it (instead of passing it through to the terminal).
    /// Session tracking needs the captured output to read the session summary.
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

fn default_restore_args() -> Vec<String> {
    ["--thinking", "high", "--id", "{session}", "{prompt}"]
        .iter()
        .map(|arg| (*arg).to_string())
        .collect()
}

impl Default for ClineAgentConfig {
    fn default() -> Self {
        Self {
            command: default_agent_command(),
            args: default_agent_args(),
            restore_args: default_restore_args(),
            pre_setup_command: None,
            capture_output: true,
        }
    }
}

/// Runs the configured agent command (cline by default) in its own process.
pub struct ClineAgent {
    config: ClineAgentConfig,
    /// Session the agent is currently running in, once reported or restored (ADR-011).
    session: Mutex<Option<SessionHandle>>,
}

impl ClineAgent {
    pub fn new(config: ClineAgentConfig) -> Self {
        Self {
            config,
            session: Mutex::new(None),
        }
    }

    /// The current session, recovering from a poisoned lock: the value is still usable, so a
    /// previous panic must not poison the whole agent.
    fn locked_session(&self) -> std::sync::MutexGuard<'_, Option<SessionHandle>> {
        self.session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Build the agent command, replacing the `{prompt}` placeholder in the args — and the
    /// `{session}` one through the dedicated `restore_args` template when a session is being
    /// restored, so the agent continues that session instead of starting a new context.
    fn build(&self, instruction: &str) -> Command {
        let session = self
            .locked_session()
            .as_ref()
            .map(|handle| handle.id().to_string());
        let template = if session.is_some() {
            &self.config.restore_args
        } else {
            &self.config.args
        };
        let args = template.iter().map(|arg| {
            arg.replace("{prompt}", instruction)
                .replace("{session}", session.as_deref().unwrap_or_default())
        });
        let mut command = Command::new(&self.config.command);
        command.args(args);
        command
    }

    /// Run the agent with captured output: log it under the "agent" target while accumulating
    /// it, then read the session id from the session summary it reports (ADR-011).
    fn run_captured(&self, instruction: &str) -> Result<(), AgentError> {
        let mut command = self.build(instruction);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(AgentError::Spawn)?;

        // Drain stderr on its own thread so a full pipe cannot deadlock the agent.
        let stderr = child.stderr.take();
        let drain = stderr.map(|pipe| std::thread::spawn(move || echo_lines(pipe)));
        let mut output = String::new();
        if let Some(stdout) = child.stdout.take() {
            echo_and_capture(stdout, &mut output);
        }

        let status = child.wait().map_err(AgentError::Wait)?;
        if let Some(handle) = drain {
            let _ = handle.join();
        }
        check_status(status, &self.config.command)?;

        // Remember the session the agent reported so it can be restored later; runs without a
        // summary keep the current session (e.g. the one that was just restored).
        if let Some(id) = parse_session_id(&output) {
            *self.locked_session() = Some(SessionHandle::new(id));
        }
        Ok(())
    }

    /// Run the agent passing its output through to the terminal. The output is not captured,
    /// so no session can be tracked in this mode.
    fn run_passthrough(&self, instruction: &str) -> Result<(), AgentError> {
        let mut command = self.build(instruction);
        let status = command.status().map_err(AgentError::Spawn)?;
        check_status(status, &self.config.command)
    }
}

impl Agent for ClineAgent {
    fn start(&self) -> Result<(), AgentError> {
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

    // ClineAgent keeps no state between tasks, so stopping it does nothing.
    fn stop(&self) -> Result<(), AgentError> {
        Ok(())
    }

    fn run(&self, instruction: &str) -> Result<(), AgentError> {
        if self.config.capture_output {
            self.run_captured(instruction)
        } else {
            self.run_passthrough(instruction)
        }
    }

    fn session(&self) -> Option<SessionHandle> {
        self.locked_session().clone()
    }

    fn clear_session(&self) -> Result<(), AgentError> {
        *self.locked_session() = None;
        Ok(())
    }

    fn restore_session(&self, session: &SessionHandle) -> Result<(), AgentError> {
        // From now on the agent runs inside the restored session (the `{session}` placeholder
        // of `restore_args`), until a run reports another session.
        *self.locked_session() = Some(session.clone());
        Ok(())
    }
}

/// Log captured agent output line by line under the dedicated "agent" target (ADR-005).
fn echo_lines<R: Read>(reader: R) {
    for line in std::io::BufReader::new(reader)
        .lines()
        .map_while(Result::ok)
    {
        tracing::info!(target: "agent", "{line}");
    }
}

/// Log the captured output under the "agent" target while accumulating it, so the session
/// summary can be parsed afterwards (ADR-011).
fn echo_and_capture<R: Read>(reader: R, output: &mut String) {
    for line in std::io::BufReader::new(reader)
        .lines()
        .map_while(Result::ok)
    {
        tracing::info!(target: "agent", "{line}");
        output.push_str(&line);
        output.push('\n');
    }
}

/// Extract the session id from a cline session summary: the `ID <id>` line, falling back to
/// the `Continue ... --id <id>` line. `None` when the output reports no session.
fn parse_session_id(output: &str) -> Option<String> {
    let mut from_continue = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("ID")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .and_then(|rest| rest.split_whitespace().next())
        {
            return Some(rest.to_string());
        }
        if from_continue.is_none()
            && let Some(flag) = trimmed
                .find("--id")
                .filter(|flag| trimmed[flag + 4..].starts_with(char::is_whitespace))
        {
            from_continue = trimmed[flag + "--id".len()..]
                .split_whitespace()
                .next()
                .map(str::to_string);
        }
    }
    from_continue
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

    fn sh(args: &[&str]) -> ClineAgentConfig {
        ClineAgentConfig {
            command: "/bin/sh".to_string(),
            args: args.iter().map(|arg| (*arg).to_string()).collect(),
            capture_output: false,
            ..ClineAgentConfig::default()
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
        let config = ClineAgentConfig {
            command: "/bin/sh".to_string(),
            args: vec![
                "-c".to_string(),
                format!("printf '%s' \"$0\" > {}", out.display()),
                "{prompt}".to_string(),
            ],
            capture_output: false,
            ..ClineAgentConfig::default()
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
    fn start_runs_the_pre_setup_command() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("prepared");
        let config = ClineAgentConfig {
            pre_setup_command: Some(format!("touch {}", marker.display())),
            ..ClineAgentConfig::default()
        };
        ClineAgent::new(config).start().unwrap();
        assert!(marker.exists());
    }

    #[test]
    fn start_without_pre_setup_is_ok() {
        ClineAgent::new(ClineAgentConfig::default())
            .start()
            .unwrap();
    }

    #[test]
    fn stop_does_nothing() {
        ClineAgent::new(ClineAgentConfig::default()).stop().unwrap();
    }

    #[test]
    fn failing_pre_setup_is_reported() {
        let config = ClineAgentConfig {
            pre_setup_command: Some("exit 7".to_string()),
            ..ClineAgentConfig::default()
        };
        let err = ClineAgent::new(config).start().unwrap_err();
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
        assert_eq!(
            config.restore_args,
            ["--thinking", "high", "--id", "{session}", "{prompt}"].map(String::from)
        );
        assert!(config.capture_output);
        assert_eq!(config.pre_setup_command, None);
    }

    #[test]
    fn session_id_is_parsed_from_the_summary() {
        let output = "\
Session Summary
  ID        1798723175494_rkm8r
  Duration  26s
  Continue  cline --id 1798723175494_rkm8r
";
        assert_eq!(
            parse_session_id(output).as_deref(),
            Some("1798723175494_rkm8r")
        );
    }

    #[test]
    fn session_id_falls_back_to_the_continue_line() {
        assert_eq!(
            parse_session_id("Continue  cline --id abc123").as_deref(),
            Some("abc123")
        );
    }

    #[test]
    fn output_without_summary_reports_no_session() {
        assert_eq!(parse_session_id("agent output line\n"), None);
        // A word merely starting with "ID" or containing "--id" is not a session summary.
        assert_eq!(parse_session_id("IDENTIFICATION\n--identifier x\n"), None);
    }

    #[test]
    fn run_reports_the_session_from_the_captured_summary() {
        let config = ClineAgentConfig {
            command: "/bin/sh".to_string(),
            args: vec!["-c".to_string(), "echo '  ID        sess-42'".to_string()],
            capture_output: true,
            ..ClineAgentConfig::default()
        };
        let agent = ClineAgent::new(config);
        agent.run("anything").unwrap();
        assert_eq!(agent.session(), Some(SessionHandle::new("sess-42")));
    }

    #[test]
    fn passthrough_runs_track_no_session() {
        let agent = ClineAgent::new(sh(&["-c", "echo '  ID        sess-42'"]));
        agent.run("anything").unwrap();
        assert_eq!(agent.session(), None);
    }

    #[test]
    fn restored_session_is_passed_through_restore_args() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("args.txt");
        // `$0 $*` records every argument the agent process received.
        let config = ClineAgentConfig {
            command: "/bin/sh".to_string(),
            args: vec![
                "-c".to_string(),
                format!("printf '%s' \"$0 $*\" > {}", out.display()),
                "{prompt}".to_string(),
            ],
            restore_args: vec![
                "-c".to_string(),
                format!("printf '%s' \"$0 $*\" > {}", out.display()),
                "--id".to_string(),
                "{session}".to_string(),
                "{prompt}".to_string(),
            ],
            capture_output: false,
            ..ClineAgentConfig::default()
        };
        let agent = ClineAgent::new(config);
        agent
            .restore_session(&SessionHandle::new("sess-9"))
            .unwrap();
        agent.run("do it").unwrap();

        let args = fs::read_to_string(out).unwrap();
        assert_eq!(args, "--id sess-9 do it");
        // A run without a summary keeps the restored session.
        assert_eq!(agent.session(), Some(SessionHandle::new("sess-9")));
    }

    #[test]
    fn clear_session_forgets_the_restored_one() {
        let agent = ClineAgent::new(ClineAgentConfig::default());
        agent
            .restore_session(&SessionHandle::new("sess-9"))
            .unwrap();
        agent.clear_session().unwrap();
        assert_eq!(agent.session(), None);
    }
}
