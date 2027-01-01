# Configuration

All sandbox settings live in the main config file. The `[sandbox]` section is **optional**;
its presence enables the sandbox.

## Full example (local socket)

```toml
# Warn at startup when no sandbox is configured (default: true).
# Set to false when the program already runs isolated (e.g. inside a container).
warn_unsandboxed = true

[sandbox]
kind = "docker"
[sandbox.config]
# Id (or name) of the already running container. Required.
container = "agent-driver-sandbox-test"
# Daemon API socket. Default: "unix:///var/run/docker.sock".
# Rootless podman: "unix:///run/user/1000/podman/podman.sock".
socket = "unix:///run/user/1000/podman/podman.sock"
```

## Full example (ssh tunnel, no local docker/podman)

Replace the local `socket` with an `[ssh]` table (the socket value is then ignored):

```toml
[sandbox]
kind = "docker"
[sandbox.config]
container = "agent-driver-sandbox-test"
[sandbox.config.ssh]
host = "localhost"        # default: localhost
port = 10022              # default: 22
user = "agent"            # required
key = "/home/agent/.ssh/id_ed25519"   # optional; ssh defaults otherwise
```

See [ssh-tunnel.md](ssh-tunnel.md) for what the remote host needs.

## Options reference

| Key | Required | Default | Meaning |
| --- | --- | --- | --- |
| `sandbox.kind` | yes (to enable) | — | Sandbox solution: only `docker` (docker/podman compatible) for now. |
| `sandbox.config.container` | yes | — | Id or name of the already running container. |
| `sandbox.config.socket` | no | `unix:///var/run/docker.sock` | Daemon API socket; `unix://` prefix optional. Ignored when `ssh` is set. |
| `sandbox.config.ssh.host` | no | `localhost` | Remote host running the daemon. |
| `sandbox.config.ssh.port` | no | `22` | SSH port of the remote host. |
| `sandbox.config.ssh.user` | yes (with `ssh`) | — | SSH user on the remote host. |
| `sandbox.config.ssh.key` | no | ssh defaults | Path of the ssh private key. |
| `warn_unsandboxed` | no | `true` | Show the startup warning when no sandbox is configured. |

## Behavior notes

- The connection to the daemon is established **at startup**: an unreachable socket (or ssh
  host) fails fast with `agent-driver: cannot connect to the sandbox: ...`.
- Unknown config keys inside `[sandbox.config]` are rejected with a clear error.
- The agent command and every `pre_setup_commands` entry run inside the container; the
  container image must contain them (a shell — `bash` if required — is assumed available).
- Output handling is unchanged: stderr is always captured and logged as errors, stdout is
  captured per the agent's `capture_stdout` flag, both under the `agent` log target.