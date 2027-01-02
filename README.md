# agent-driver

`agent-driver` is a small daemon that executes markdown task files sequentially through the
[Cline](https://cline.bot) CLI (or any other agent implementing the same small `Agent` trait).

It is meant to sit in front of an AI coding agent and let it work through a queue of tasks
without human interaction: drop a numbered markdown file in a folder, and the agent will pick
it up, run it, and commit the result.

## How it works

1. Tasks are plain markdown files in the input folder configured via the `folder` input
   adapter, one file per task. A numeric prefix orders them: `001-first.md`, `002-second.md`,
   ...
2. The daemon polls the input and picks the first (lowest-numbered) task.
3. The task is copied to a temporary *prompted* file that may be extended with ending
   instructions (verify the work, git commit it), depending on configuration.
4. The agent (cline) is launched with the instruction `read instruction in @<path to the
   prompted file>`, after an optional pre-setup command (e.g. agent authentication).
5. On success, both the original task and the prompted copy (`<name>-prompted.md`) are moved
   to the completed folder configured via the `folder` output adapter, and the daemon
   continues with the next task.
6. When no task is left, the daemon either sleeps and waits for new tasks, or quits, based on
   the `quit` config option.
7. If the agent fails (non-zero exit status), the daemon logs an error and quits.

## Usage

```sh
cargo build --release
./target/release/agent-driver --config /path/to/config.toml
```

The program is built around three *contracts* — `Input` (where tasks come from), `Output`
(what happens when a task succeeded) and `Agent` (what executes the tasks) — each selected
in the config by a `kind` and implemented by adapters. Example `config.toml`:

```toml
# Quit when no task is left instead of sleeping forever.
quit = false

# Append ending instructions to each task prompt.
include_verify = true
include_commit = true

# Where tasks come from: scan a folder for *.md task files, executed in numeric order.
[input]
kind = "folder"
[input.config]
folder = "./tasks"

# What happens on success: move the task file to the completed folder.
[output]
kind = "folder"
[output.config]
tasks = "./tasks"
completed = "./completed"

[agent]
# Agent command and arguments. The placeholder {prompt} is replaced by the instruction.
kind = "cline"
[agent.config]
command = "cline"
args = ["--thinking", "high", "{prompt}"]

# Optional commands run in order before the first task (e.g. agent authentication), each
# with the same command/args shape as the agent config above.
# pre_setup_commands = [
#   { command = "cline", args = ["auth", "-p", "openai", "-k", "guest", "-m", "model.gguf", "-b", "http://127.0.0.1:10100/inference/v1"] },
# ]

# true (default): capture agent stdout and re-log it under the "agent" target.
# false: discard agent stdout. The agent stderr is always captured and logged as errors.
capture_stdout = true
```

Each adapter reads its own configuration from the opaque `[...config]` table, so adapters
can have totally different settings. Ready-to-paste examples live in the
[`config/`](config) folder: a full `agent-driver.toml` plus one snippet per supported
adapter in `config/adapters/`.

## Selecting an agent per task

The input and output adapters are fixed at startup, but the **agent** can be overridden per
task. A task markdown may open with a `---` delimited header naming the agent to use:

```markdown
---
agent-driver.agent: fast
---

Do the quick version of this task.
```

The header is dropped before the task is handed to the agent, so only the prompt itself runs.
The named agent must exist in the `[agents.<name>]` sections of the config (same shape as the
default `[agent]`); a task without such a header uses the default agent:

```toml
[agents.fast]
kind = "cline"
[agents.fast.config]
command = "cline"
args = ["--thinking", "low", "{prompt}"]
```

When a task requests a different agent, the daemon stops the currently running one and starts
the requested agent (each agent is started once and reused across tasks). Agents are started
on the first task and stopped when the program quits. See ADR-010 in
[`docs/adr/`](docs/adr/).

## Sandbox (recommended)

By default the agent runs directly on the machine with full access to the local resources,
and the daemon warns about it at startup. Running the agent in a sandbox — an already
running container of a docker compatible runtime (podman, docker) — is highly encouraged:
the agent command and its pre-setup commands are then executed inside the container, with
their output captured and logged as usual.

The sandbox is enabled by a `[sandbox]` section (`kind = "docker"`, same shape as the other
adapters). It reaches the daemon either over a local socket — with a custom path, like the
rootless podman one — or through an ssh tunnel to a remote daemon host (no local
docker/podman needed):

```toml
[sandbox]
kind = "docker"
[sandbox.config]
container = "<id or name of the already running container>"
socket = "unix:///run/user/1000/podman/podman.sock"

# ... or, instead of the local socket, an ssh tunnel to the daemon host:
# [sandbox.config.ssh]
# host = "remote.example.com"
# port = 22
# user = "agent"
# key = "/home/agent/.ssh/id_ed25519"   # optional, ssh defaults otherwise
```

The container must be **already running**: the sandbox only executes commands in it, it
never starts or stops containers. When no sandbox is configured, the daemon warns at
startup; set `warn_unsandboxed = false` to silence it (e.g. when the program itself already
runs inside a container). See ADR-011 in [`docs/adr/`](docs/adr/).

## Logging

Logs are controlled with the standard `RUST_LOG` environment variable; when unset, the default
level is `info`. Agent output is logged at `INFO` level under the dedicated `agent` target, so
you can e.g. run with `RUST_LOG=info,agent=info` (or just unset it) to follow what the agent is
doing. Each task logs when it starts and when it finishes, with its duration.

## Documentation

- [docs/architecture.md](docs/architecture.md) — architecture overview with diagrams
- [docs/adr/](docs/adr/) — architecture decision records, one file per decision
- [docs/sandbox-guide/](docs/sandbox-guide/) — practical sandbox guide: setup, configuration,
  ssh tunnel, testing and troubleshooting
- [docs/helloworld-guide/](docs/helloworld-guide/) — step-by-step hello world example: copy the
  example workspace, start the container, run agent-driver through the real cline agent and
  explore the results
- [AGENTS.md](AGENTS.md) — instructions and ADR index for AI agents working on this codebase

## Development

```sh
cargo build
cargo test
```

Unit tests cover each module; the integration tests in `tests/` run the real binary end to end
against a mock agent script (never the real cline). A `Makefile` wraps the regular commands:

```sh
make build   # build the project
make run     # run the daemon with the example config
make test    # unit + integration tests (e2e ignored)
make e2e     # the real end-to-end tests (see below)
make fmt     # format the code
make lint    # clippy on all targets
make deny    # license, advisory, ban and source checks (cargo deny)
```

## License

`agent-driver` is free software licensed under the **GNU General Public License v3 or
later** — see [LICENSE](LICENSE). All current dependencies use licenses compatible with
it; `make deny` (cargo-deny) enforces this on every dependency.

## End-to-end tests

The e2e tests in `tests/e2e.rs` are the *real* ones: they run the daemon through the real
[Cline](https://cline.bot) CLI on a hello world scenario (create a `hello-e2e` cargo binary,
document it, add a clap `--name` option), one task per markdown fixture in
`tests/fixtures/e2e/tasks/`. The run uses the cline agent with `--thinking low`, quits once
done, verifies and commits each task, and works entirely in temporary input/output/work
folders.

They are **ignored by default** because they expect cline to be already configured
(authentication, model, ...) beforehand — no pre-setup command is run. To run them:

```sh
# with cline configured (e.g. `cline auth -p ... -k ... -m ... -b ...`)
make e2e
# or equivalently
cargo test --test e2e -- --ignored --nocapture --test-threads=1
```

When the run completes, the input folder is empty and the output folder holds all prompt
results (the archived tasks and their prompted copies). The produced `hello-e2e` code is
checked only for its key artifacts (required files, clap usage), since the exact code each
model writes is not deterministic.