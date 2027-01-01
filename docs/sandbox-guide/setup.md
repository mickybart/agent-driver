# Setup

## What you need

- A **docker compatible daemon**: podman (rootless or rootful) or docker. The sandbox talks
  to its API through the bollard crate; podman's API is docker compatible.
- An **already running container** to sandbox into. The daemon never starts or stops
  containers — it only executes commands in them.
- A **reachable daemon socket** from the machine running agent-driver: either a local
  (or host-shared) unix socket, or an ssh tunnel to a remote host
  (see [ssh-tunnel.md](ssh-tunnel.md)).

## The podman socket

Rootless podman exposes its API socket at:

```
unix:///run/user/$(id -u)/podman/podman.sock
```

On a normal user session the socket service is started with:

```sh
systemctl --user enable --now podman.socket
```

Check the socket serves the API (this is also the base command to operate podman remotely
when the socket is shared, e.g. from inside a container):

```sh
podman --remote --url "unix:///run/user/$(id -u)/podman/podman.sock" info
```

Point the sandbox config at it with the `socket` key:

```toml
[sandbox.config]
socket = "unix:///run/user/1000/podman/podman.sock"
```

Both `unix://<path>` and a plain `<path>` are accepted.

## Warning about shared sockets

The socket above is often **shared with the host** (mounted into development containers).
Only ever operate on resources you created yourself for testing: never remove or stop
existing images/containers that you did not create.

## Preparing a test container

Any container with a shell (`/bin/sh`, and `bash` if your commands need it) is enough to
test the sandbox with mocked agent commands:

```sh
podman --remote --url "unix:///run/user/$(id -u)/podman/podman.sock" \
  run -d --name agent-driver-sandbox-test localhost/agent-rust sleep infinity
```

Clean it up when done (only containers you created!):

```sh
podman --remote --url "unix:///run/user/$(id -u)/podman/podman.sock" \
  rm -f agent-driver-sandbox-test
```

For a **real** cline run, the image must contain the cline binary, and — important — the
prompt is delivered through a temporary file on the machine running agent-driver
(ADR-004): that temp folder must be **mounted into the container** (or aligned via `TMPDIR`)
so cline can read `@<path to the prompted file>`.