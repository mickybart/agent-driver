# Sandbox guide

Practical guide for the agent-driver sandbox feature (ADR-011): running the agent inside an
**already running** container of a docker compatible runtime (podman, docker) instead of
directly on the local machine.

The sandbox is optional but highly encouraged. Without it, the daemon warns at startup that
the agent has full access to the local resources; `warn_unsandboxed = false` silences it.

## Contents

1. [setup.md](setup.md) — prerequisites: daemon access, the podman socket, and how to have a
   test container ready.
2. [configuration.md](configuration.md) — every `[sandbox]` config option with examples
   (local socket and ssh tunnel).
3. [ssh-tunnel.md](ssh-tunnel.md) — reaching a remote daemon over ssh, including the
   `docker`/podman shim needed on the remote host.
4. [testing.md](testing.md) — how to test the sandbox: automated tests and the manual
   end-to-end recipe used during development.
5. [troubleshooting.md](troubleshooting.md) — known errors and their fixes.

## Quick example

```toml
[sandbox]
kind = "docker"
[sandbox.config]
container = "<id or name of the already running container>"
socket = "unix:///run/user/1000/podman/podman.sock"
```

With that config, the agent command and its pre-setup commands are executed **inside the
container** (via `docker exec`-style API calls); their output is captured and logged under
the `agent` target exactly like the local execution. The daemon never starts or stops the
container: it must already be running.