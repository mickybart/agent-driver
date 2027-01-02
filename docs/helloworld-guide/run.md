# Run the hello world

You should still be **inside the container** (previous step). Everything below happens there.

## 1. Build agent-driver

```sh
cd /agent-driver
cargo build --release
```

The first build takes a few minutes.

## 2. Launch the run

```sh
cd /workspace
CLINE_TRUST_WORKSPACE=1 /agent-driver/target/release/agent-driver --config /workspace/helloworld.toml
```

(The environment variable just tells cline to accept the workspace without an interactive
confirmation; the run is not interactive.)

From there the program does everything by itself:

1. it authenticates cline against the local model server and configures the git identity
   (`demo`) — the `pre_setup_commands` of the config;
2. it picks the 3 tasks of `/workspace/helloworld-plan` **in numeric order**;
3. each task is handed to cline (`--thinking low`), which writes the code, **verifies** it and
   **commits** it with git;
4. when a task succeeds, it is moved to `/workspace/helloworld-completed` and the next one
   starts;
5. when the last task is done, the program quits (the config sets `quit = true`).

Expect the run to take a while (several minutes per task with a local model). The log shows the
task lifecycle (`task started`, `task finished`, ...) and the agent output under the `agent`
log target.

When the program exits you are back at the container prompt: the hello world is done. Continue
with [results.md](results.md) to see what it produced.