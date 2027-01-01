# Troubleshooting

Errors are reported by the daemon at startup or as task failures; the table lists the known
ones and their fixes.

| Error | Cause | Fix |
| --- | --- | --- |
| `cannot connect to the sandbox: ... socket not found` | Wrong `socket` path, or the daemon socket service is not running. | Check the path (`ls -l /run/user/$(id -u)/podman/podman.sock`) and start the service (`systemctl --user enable --now podman.socket`). See [setup.md](setup.md). |
| `cannot connect to the sandbox: invalid Docker SSH address` / ssh errors | Bad `[sandbox.config.ssh]` values, or the ssh host/key is not reachable. | Verify `ssh -p <port> <user>@<host>` works interactively first. See [ssh-tunnel.md](ssh-tunnel.md). |
| `docker: command not found` (visible in `bollard::ssh` logs) | The remote host has no `docker` command for non-interactive ssh shells (podman only). | Install `podman-docker` or create the user-level shim; remember the PATH export must be at the **top** of `~/.bashrc` (Debian's `.bashrc` early-returns for non-interactive shells). |
| `command required for rootless mode with multiple IDs: exec: "newuidmap": ... not found` (over ssh) | The remote `podman` CLI tried to bootstrap its own rootless instance instead of using the shared socket (missing `DOCKER_HOST`/writable runtime dir in the ssh session). | Use the `--remote --url` shim (points podman at the existing socket) instead of relying on env defaults; or install `uidmap`/`newuidmap` on the remote. |
| `mkdir /run/user/<uid>/libpod: permission denied` (over ssh) | `/run/user/<uid>` is root-owned in this environment; the podman CLI wants to create its runtime layout there. | Same as above: the shim with `--remote --url` connects to the existing socket and avoids the bootstrap. |
| `No such container` / exec creation fails | The container is not running, or the id/name exists on the wrong daemon (remote vs local). | `podman ps` on the daemon the sandbox talks to; the container must be **already running** — the sandbox never starts it. |
| `'<command>' exited with Some(N) inside the sandbox` | The mocked/real command failed inside the container (expected behavior when testing failures). | Inspect the container logs/output (stderr is logged as errors under the `agent` target). |
| Real cline cannot read `@<path to the prompted file>` | The prompt temp file lives on the agent-driver machine, not in the container (ADR-004). | Mount the temp folder into the container, or align `TMPDIR` so the path resolves inside. |
| `invalid config for sandbox adapter 'docker': ...` | Unknown/missing key in `[sandbox.config]` (`container` is required). | Compare with the reference in [configuration.md](configuration.md). |
| Startup warning despite a sandbox configured | The `[sandbox]` section is missing or commented out. | Check the main config; the section's presence is what enables the sandbox. |