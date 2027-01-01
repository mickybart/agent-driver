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

//! The `docker` sandbox adapter (ADR-011): the [`Sandbox`] implementation running agent
//! commands inside an **already running** container of a docker compatible runtime (podman,
//! docker, ...) through its daemon API, using the bollard crate.
//!
//! Two connection modes are supported, selected in the config:
//!
//! - a local (or host-shared) daemon **socket**, with a custom path like the rootless
//!   podman one: `unix:///run/user/1000/podman/podman.sock`;
//! - an **ssh tunnel** to a remote daemon host (no local docker/podman needed): bollard
//!   drives the system `ssh` to run the daemon forwarder (`docker system dial-stdio`) on
//!   the remote host.
//!
//! The container is never started or stopped here: the commands are simply executed inside
//! it (`create_exec`/`start_exec`), with their stdout/stderr captured and logged under the
//! "agent" target exactly like the local agent execution.

use bollard::container::LogOutput;
use bollard::exec::{CreateExecOptions, StartExecResults};
use bollard::{API_DEFAULT_VERSION, Docker, KnownHosts, SshOptions};
use futures_util::TryStreamExt;
use serde::Deserialize;

use crate::contracts::sandbox::{Sandbox, SandboxError};

/// Read/write timeout (seconds) used for the daemon API connections.
const CONNECT_TIMEOUT_SECS: u64 = 120;

/// Specialized configuration of the `docker` sandbox adapter, mapped from the opaque
/// `[sandbox.config]` section of the main config at startup.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockerSandboxConfig {
    /// Id (or name) of the container the agent commands run in. It must already be running:
    /// the sandbox never starts or stops containers.
    pub container: String,

    /// Daemon API socket of the docker compatible runtime: `unix://<path>` (or a plain
    /// path), e.g. the rootless podman socket
    /// `unix:///run/user/1000/podman/podman.sock`. Ignored when an `ssh` tunnel is set.
    #[serde(default = "default_socket")]
    pub socket: String,

    /// Optional ssh tunnel to the daemon host: the commands are forwarded over ssh to the
    /// remote `docker`/`podman` CLI, so no local docker/podman is needed.
    #[serde(default)]
    pub ssh: Option<SshTunnelConfig>,
}

fn default_socket() -> String {
    "unix:///var/run/docker.sock".to_string()
}

/// SSH tunnel reaching the daemon host: bollard authenticates with the system `ssh` and
/// runs the daemon forwarder there.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SshTunnelConfig {
    /// Remote host running the docker compatible daemon.
    #[serde(default = "default_host")]
    pub host: String,

    /// SSH port of the remote host.
    #[serde(default = "default_port")]
    pub port: u16,

    /// SSH user on the remote host.
    pub user: String,

    /// Optional path of the ssh private key to authenticate with (ssh defaults otherwise).
    #[serde(default)]
    pub key: Option<String>,
}

fn default_host() -> String {
    "localhost".to_string()
}

fn default_port() -> u16 {
    22
}

/// A docker compatible sandbox executing commands inside an already running container.
#[derive(Debug)]
pub struct DockerSandbox {
    docker: Docker,
    container: String,
}

impl DockerSandbox {
    /// Connect to the configured daemon — locally over its socket, or through the ssh
    /// tunnel — failing fast at startup when the daemon is unreachable.
    pub fn connect(config: DockerSandboxConfig) -> Result<Self, SandboxError> {
        let docker = connect_docker(&config)?;
        Ok(Self {
            docker,
            container: config.container,
        })
    }

    /// Attach to the exec output and log it line by line like the local agent execution:
    /// stdout under the "agent" target when captured, stderr always at error level.
    async fn attach_output(&self, exec_id: &str, capture_stdout: bool) -> Result<(), SandboxError> {
        let started = self
            .docker
            .start_exec(exec_id, None)
            .await
            .map_err(|source| SandboxError::Exec(source.into()))?;
        let output = match started {
            StartExecResults::Attached { output, .. } => output,
            StartExecResults::Detached => {
                return Err(SandboxError::Exec("the exec output is detached".into()));
            }
        };

        // Chunks may split lines or hold several of them: reassemble before logging.
        let mut stdout = LineBuffer::default();
        let mut stderr = LineBuffer::default();
        let mut chunks = output;
        while let Some(chunk) = chunks
            .try_next()
            .await
            .map_err(|e| SandboxError::Exec(e.into()))?
        {
            match chunk {
                LogOutput::StdOut { message } => {
                    if capture_stdout {
                        for line in stdout.push(&message) {
                            tracing::info!(target: "agent", "{line}");
                        }
                    }
                }
                LogOutput::StdErr { message } => {
                    for line in stderr.push(&message) {
                        tracing::error!(target: "agent", "{line}");
                    }
                }
                _ => {}
            }
        }
        // Flush the trailing partial lines left when the output has no final newline.
        if let Some(line) = stdout.finish() {
            tracing::info!(target: "agent", "{line}");
        }
        if let Some(line) = stderr.finish() {
            tracing::error!(target: "agent", "{line}");
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl Sandbox for DockerSandbox {
    async fn exec(
        &self,
        command: &str,
        args: &[String],
        capture_stdout: bool,
    ) -> Result<(), SandboxError> {
        let mut cmd = vec![command.to_string()];
        cmd.extend(args.iter().cloned());
        let created = self
            .docker
            .create_exec(
                &self.container,
                CreateExecOptions {
                    cmd: Some(cmd),
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    ..Default::default()
                },
            )
            .await
            .map_err(|source| SandboxError::Exec(source.into()))?;

        self.attach_output(&created.id, capture_stdout).await?;

        // The exec stream reports the output only: the exit code comes from the inspection.
        let inspect = self
            .docker
            .inspect_exec(&created.id)
            .await
            .map_err(|source| SandboxError::Exec(source.into()))?;
        match inspect.exit_code {
            Some(0) => Ok(()),
            Some(code) => Err(SandboxError::NonZeroExit {
                command: command.to_string(),
                code: Some(code as i32),
            }),
            None => Err(SandboxError::Exec(
                "the exec instance reported no exit code".into(),
            )),
        }
    }
}

/// Connect to the docker compatible daemon: through the ssh tunnel when configured, or
/// directly over the (custom) local socket otherwise.
fn connect_docker(config: &DockerSandboxConfig) -> Result<Docker, SandboxError> {
    let fail = |source: bollard::errors::Error| SandboxError::Connect(source.into());
    match &config.ssh {
        Some(tunnel) => {
            let addr = format!("ssh://{}@{}:{}", tunnel.user, tunnel.host, tunnel.port);
            let mut options = SshOptions::new()
                // Trust the host key on the first connection, like `StrictHostKeyChecking
                // =accept-new` does for the interactive ssh client.
                .with_known_hosts_check(KnownHosts::Add);
            if let Some(key) = &tunnel.key {
                options = options.with_keypair_path(key.clone());
            }
            Docker::connect_with_ssh_options(
                &addr,
                CONNECT_TIMEOUT_SECS,
                API_DEFAULT_VERSION,
                options,
            )
            .map_err(fail)
        }
        None => {
            Docker::connect_with_unix(&config.socket, CONNECT_TIMEOUT_SECS, API_DEFAULT_VERSION)
                .map_err(fail)
        }
    }
}

/// Reassembles the exec output chunks into lines: a chunk may split a line or hold several.
#[derive(Default)]
struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    /// Add a chunk of bytes and return the lines it completed (without the newline).
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
            let line = String::from_utf8_lossy(&self.pending[..end]);
            lines.push(line.trim_end_matches('\r').to_string());
            self.pending.drain(..=end);
        }
        lines
    }

    /// The trailing partial line left when the output ends without a final newline.
    fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            None
        } else {
            Some(String::from_utf8_lossy(&std::mem::take(&mut self.pending)).into_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_to_the_docker_socket() {
        let config: DockerSandboxConfig = toml::from_str("container = \"abc123\"\n").unwrap();
        assert_eq!(config.container, "abc123");
        assert_eq!(config.socket, "unix:///var/run/docker.sock");
        assert!(config.ssh.is_none());
    }

    #[test]
    fn config_accepts_a_custom_socket_path() {
        let config: DockerSandboxConfig = toml::from_str(
            "container = \"abc\"\nsocket = \"unix:///run/user/1000/podman/podman.sock\"\n",
        )
        .unwrap();
        assert_eq!(config.socket, "unix:///run/user/1000/podman/podman.sock");
    }

    #[test]
    fn config_accepts_an_ssh_tunnel() {
        let config: DockerSandboxConfig = toml::from_str(
            "container = \"abc\"\n[ssh]\nhost = \"remote\"\nport = 10022\nuser = \"agent\"\nkey = \"/home/agent/id_rsa\"\n",
        )
        .unwrap();
        let tunnel = config.ssh.unwrap();
        assert_eq!(tunnel.host, "remote");
        assert_eq!(tunnel.port, 10022);
        assert_eq!(tunnel.user, "agent");
        assert_eq!(tunnel.key.as_deref(), Some("/home/agent/id_rsa"));
    }

    #[test]
    fn ssh_tunnel_host_and_port_have_defaults() {
        let config: DockerSandboxConfig =
            toml::from_str("container = \"abc\"\n[ssh]\nuser = \"agent\"\n").unwrap();
        let tunnel = config.ssh.unwrap();
        assert_eq!(tunnel.host, "localhost");
        assert_eq!(tunnel.port, 22);
        assert!(tunnel.key.is_none());
    }

    #[test]
    fn unknown_config_field_is_an_error() {
        assert!(toml::from_str::<DockerSandboxConfig>("container = \"a\"\nnope = 1\n").is_err());
    }

    #[test]
    fn connecting_to_a_missing_socket_fails() {
        let config = DockerSandboxConfig {
            container: "abc".to_string(),
            socket: "unix:///tmp/definitely-missing.sock".to_string(),
            ssh: None,
        };
        let err = DockerSandbox::connect(config).unwrap_err();
        assert!(matches!(err, SandboxError::Connect(_)), "{err}");
    }

    #[test]
    fn line_buffer_reassembles_split_and_grouped_lines() {
        let mut buffer = LineBuffer::default();
        assert_eq!(buffer.push(b"first\nsecond\n"), vec!["first", "second"]);
        // A line split across chunks is completed by the second push.
        assert_eq!(buffer.push(b"spl"), Vec::<String>::new());
        assert_eq!(buffer.push(b"it lines\n"), vec!["split lines"]);
        // Carriage returns are stripped, and `finish` flushes the trailing partial line.
        assert_eq!(buffer.push(b"crlf\r\n"), vec!["crlf"]);
        assert_eq!(buffer.push(b"tail"), Vec::<String>::new());
        assert_eq!(buffer.finish().as_deref(), Some("tail"));
        assert!(buffer.finish().is_none());
    }
}
