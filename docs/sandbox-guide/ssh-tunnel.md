# SSH tunnel to a remote daemon

The `ssh` connection mode lets agent-driver reach a daemon on a **remote host** without any
local docker/podman.

## How it works

Bollard's ssh transport drives the **system `ssh` binary** (multiplexed session) and runs

```sh
docker system dial-stdio
```

**on the remote host**, speaking the Docker API over that ssh channel. Two consequences:

1. The remote host must have a **`docker` command** in the PATH of *non-interactive* ssh
   shells (this is what `podman-docker` packages provide; with podman alone you need the
   shim below).
2. The host key is trusted on the **first connection** automatically (equivalent to
   `StrictHostKeyChecking=accept-new`); no manual `known_hosts` setup is needed.

## Remote host with podman: the `docker` shim

If the remote only has `podman`, create a user-level shim (no root needed):

```sh
mkdir -p ~/.local/bin
cat > ~/.local/bin/docker <<'EOF'
#!/bin/sh
exec podman --remote --url "unix:///run/user/$(id -u)/podman/podman.sock" "$@"
EOF
chmod +x ~/.local/bin/docker
```

Then make sure non-interactive ssh shells find it. **Put the PATH export at the *top* of
`~/.bashrc`** — ssh runs `bash ~/.bashrc` for remote commands, but Debian's `.bashrc` starts
with an early `return` for non-interactive shells, so anything appended at the end never
runs:

```sh
# FIRST line of ~/.bashrc:
export PATH="$HOME/.local/bin:$PATH"
```

Verify from your machine:

```sh
ssh -p <port> <user>@<host> 'docker version'
```

(The remote `podman` uses the same rootless socket path as locally, which is exactly what
the shim points at.)

## agent-driver config

```toml
[sandbox]
kind = "docker"
[sandbox.config]
container = "<id or name of a container running on the REMOTE host>"
[sandbox.config.ssh]
host = "remote.example.com"
port = 22
user = "agent"
key = "/home/agent/.ssh/id_ed25519"   # optional
```

Note: the `container` id/name is resolved on the **remote** daemon.

## Testing against a local sshd

A convenient way to try the tunnel without a second machine is an sshd on the same host
(forwarding to the same, host-shared podman socket). With the helper scripts available in
this development environment:

```sh
sudo /usr/local/sbin/start-agent-sshd
ssh -p 10022 agent@localhost          # host key trusted automatically
sudo /usr/local/sbin/stop-agent-sshd
```

Point the tunnel config at `host = "localhost"`, `port = 10022`, `user = "agent"` and the
container running there; the connection then uses the same socket path as locally.