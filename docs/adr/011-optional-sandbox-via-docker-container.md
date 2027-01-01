# 011 — Optional sandbox running the agent in a docker compatible container

- **Date:** 2027-01-01
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

Agents run with full access to the local resources. Running them in an external isolation
solution (podman, docker, ...) is highly encouraged but must stay optional: the program can
already be executed inside a container, where an extra sandbox layer adds no value. The
sandbox must reach the daemon either over a local (or host-shared) socket — with a custom
path like the rootless podman one — or through an ssh tunnel when no local docker/podman
exists.

## Decision

A new **`Sandbox` contract** (`contracts/sandbox.rs`) exposes a single
`exec(command, args, capture_stdout)` operation; its first implementation, the **`docker`
kind** (`adapters/docker_sandbox.rs`), talks to docker compatible daemon APIs through the
**bollard** crate and supports two connection modes:

- a local daemon **socket** with a custom path in the config
  (e.g. `unix:///run/user/1000/podman/podman.sock`, like `DOCKER_HOST` does on the CLI);
- an **ssh tunnel** to a remote daemon host: bollard drives the system `ssh` to run the
  daemon forwarder (`docker system dial-stdio`) on the remote host, so no local
  docker/podman is needed.

The container is expected to be **already running**: the sandbox only executes commands in
it (`create_exec`/`start_exec`), it never starts or stops containers.

Configuration lives in the main config: the presence of the `[sandbox]` section enables the
sandbox, with the same `kind` + opaque `config` shape as the adapters (only `docker` for
now). A separate `warn_unsandboxed` flag (default `true`) controls the startup warning shown
when no sandbox is configured, so containers running the program can silence it.

The `cline` adapter runs the agent command and the pre-setup commands either locally (the
previous behaviour, unchanged) or through the sandbox; in both cases stdout/stderr are
captured and logged under the `agent` target, honoring the same `capture_stdout` flag.
Connecting to the daemon happens at startup, so an unreachable daemon fails fast.

Two dependencies are added for this: **bollard** (the docker/podman API client, including
its ssh transport) and **futures-util** (executing the exec output streams).

## Consequences

The sandbox feature is fully optional: without a `[sandbox]` section everything runs exactly
as before (plus the startup warning, unless `warn_unsandboxed = false`). Sandboxed
end-to-end runs are covered by the ignored tests in `tests/sandbox.rs`, which need a
reachable daemon and a running container.