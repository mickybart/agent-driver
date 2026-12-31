# agent-driver

`agent-driver` is a small daemon that executes markdown task files sequentially through the
[Cline](https://cline.bot) CLI (or any other agent implementing the same small `Agent` trait).

It is meant to sit in front of an AI coding agent and let it work through a queue of tasks
without human interaction: drop a numbered markdown file in a folder, and the agent will pick
it up, run it, and commit the result.

## How it works

1. Tasks are plain markdown files in the `input_tasks` folder, one file per task. A numeric
   prefix orders them: `001-first.md`, `002-second.md`, ...
2. The daemon polls the folder and picks the first (lowest-numbered) task.
3. The task is copied to a temporary *prompted* file that may be extended with ending
   instructions (verify the work, git commit it), depending on configuration.
4. The agent (cline) is launched with the instruction `read instruction in @<path to the
   prompted file>`, after an optional pre-setup command (e.g. agent authentication).
5. On success, both the original task and the prompted copy (`<name>-prompted.md`) are moved
   to the `completed_tasks` folder, and the daemon continues with the next task.
6. When no task is left, the daemon either sleeps and waits for new tasks, or quits, based on
   the `quit` config option.
7. If the agent fails (non-zero exit status), the daemon logs an error and quits.

## Usage

```sh
cargo build --release
./target/release/agent-driver --config /path/to/config.toml
```

Example `config.toml`:

```toml
# Quit when no task is left instead of sleeping forever.
quit = false

# Folder scanned for *.md task files, executed in numeric order.
input_tasks = "./tasks"

# Folder where completed tasks are moved.
completed_tasks = "./completed"

[agent]
# Agent command and arguments. The placeholder {prompt} is replaced by the instruction.
command = "cline"
args = ["--thinking", "high", "{prompt}"]

# Optional shell command run before the first task (e.g. agent authentication).
# pre_setup_command = 'cline auth -p openai -k "guest" -m "model.gguf" -b "http://127.0.0.1:10100/inference/v1"'

# Append ending instructions to each task prompt.
include_verify = true
include_commit = true

# true (default): capture agent output and re-log it under the "agent" target.
# false: pass agent output through to the terminal.
capture_output = true
```

## Logging

Logs are controlled with the standard `RUST_LOG` environment variable; when unset, the default
level is `info`. Agent output is logged at `INFO` level under the dedicated `agent` target, so
you can e.g. run with `RUST_LOG=info,agent=info` (or just unset it) to follow what the agent is
doing. Each task logs when it starts and when it finishes, with its duration.

## Documentation

- [docs/architecture.md](docs/architecture.md) — architecture overview with diagrams
- [AGENTS.md](AGENTS.md) — ADRs and instructions for AI agents working on this codebase

## Development

```sh
cargo build
cargo test
```

Unit tests cover each module; the integration tests in `tests/` run the real binary end to end
against a mock agent script (never the real cline).