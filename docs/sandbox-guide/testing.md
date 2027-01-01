# Testing the sandbox

## Automated tests

```sh
make test          # unit + integration tests (sandbox container test is ignored)
```

- **Unit tests** cover the config mapping (`src/config.rs`), the sandbox routing and failure
  propagation in the cline agent (`src/adapters/cline_agent.rs`), the daemon connection
  errors and the output line reassembly (`src/adapters/docker_sandbox.rs`,
  `src/adapters/mod.rs`).
- **`tests/sandbox.rs`** runs the real binary:
  - the startup warning and its suppression run always (no daemon needed);
  - the sandboxed end-to-end test is **ignored**: it needs a reachable daemon and an already
    running container.

Run the ignored one with:

```sh
export AGENT_DRIVER_SANDBOX_CONTAINER=agent-driver-sandbox-test
export AGENT_DRIVER_SANDBOX_SOCKET=unix:///run/user/$(id -u)/podman/podman.sock  # optional
cargo test --test sandbox -- --ignored
```

## Manual end-to-end recipe

This is the recipe used during development; it mocks cline (never runs the real one) and
only touches resources it creates.

1. Start a throwaway container (any image with `/bin/sh`):

   ```sh
   SOCK="unix:///run/user/$(id -u)/podman/podman.sock"
   podman --remote --url $SOCK run -d --name agent-driver-sandbox-test \
     localhost/agent-rust sleep infinity
   ```

2. Write a config with a mocked agent (echoes instead of running cline):

   ```toml
   quit = true

   [input]
   kind = "folder"
   [input.config]
   folder = "/tmp/sandbox-test/tasks"

   [output]
   kind = "folder"
   [output.config]
   tasks = "/tmp/sandbox-test/tasks"
   completed = "/tmp/sandbox-test/completed"

   [agent]
   kind = "cline"
   [agent.config]
   command = "/bin/sh"
   args = ["-c", "echo mocked cline ran"]
   pre_setup_commands = [
     { command = "/bin/sh", args = ["-c", "echo mocked pre-setup ran"] },
   ]

   [sandbox]
   kind = "docker"
   [sandbox.config]
   container = "agent-driver-sandbox-test"
   socket = "unix:///run/user/1000/podman/podman.sock"
   ```

3. Drop a task and run:

   ```sh
   mkdir -p /tmp/sandbox-test/tasks && echo '# my task' > /tmp/sandbox-test/tasks/001-first.md
   ./target/debug/agent-driver --config /tmp/sandbox-test/config.toml
   ```

4. Expect: `mocked pre-setup ran` and `mocked cline ran` logged under the `agent` target,
   the task archived into `completed/`, and exit code 0. Changing the mock to `exit 4` must
   log `'/bin/sh' exited with Some(4) inside the sandbox`, keep the task in `tasks/` and
   exit non-zero.

5. Clean up **only what you created**:

   ```sh
   podman --remote --url $SOCK rm -f agent-driver-sandbox-test
   rm -rf /tmp/sandbox-test
   ```

## Testing the ssh tunnel

Follow [ssh-tunnel.md](ssh-tunnel.md): the config is identical except `[sandbox.config.ssh]`
replaces `socket`. With the local sshd helper (`start-agent-sshd`, port 10022) the same
recipe above works unchanged — the only difference is that the container and the daemon are
reached over ssh.