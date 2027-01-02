# Run the hello world

Everything below happens **on your machine** (the host).

## 1. Build agent-driver

```sh
cd agent-driver
cargo build --release
cd ..
```

The first build takes a few minutes.

## 2. Launch the run

From the folder that contains **both** `agent-driver/` and `helloworld-workspace/`:

```sh
TMPDIR="$(pwd)/helloworld-tmp" ./agent-driver/target/release/agent-driver --config helloworld-workspace/helloworld.toml
```

`TMPDIR` points the daemon at the shared temp folder created in the setup step, so the agent
inside the container can read the task files it writes there.

From there the program does everything by itself:

1. it connects to the sandbox through your podman socket (it fails fast with a clear error if
   the socket or the container is unreachable);
2. it authenticates cline against the local model server and configures the git identity
   (`demo`) — the `pre_setup_commands` of the config, executed **inside the sandbox
   container**;
3. it picks the 3 tasks of `helloworld-workspace/helloworld-plan` **in numeric order**;
4. each task is handed to cline (`--thinking low`) inside the container, which writes the code
   at `/workspace` (your mounted copy), **verifies** it and **commits** it with git;
5. when a task succeeds, the daemon moves it to `helloworld-workspace/helloworld-completed`
   and the next one starts;
6. when the last task is done, the program quits (the config sets `quit = true`).

Expect the run to take a while (several minutes per task with a local model). The log shows
the task lifecycle (`task started`, `task finished`, ...) and the agent output under the
`agent` log target.

When the program exits the hello world is done: continue with [results.md](results.md) to see
what it produced.