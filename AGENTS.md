# AGENTS.md

Instructions and architectural decisions for AI agents (and humans) working on this codebase.

## Working rules

- Keep the code review-friendly: small files, one concern per file, short functions. Do not
  pile logic into `main.rs`; add a focused module instead.
- Every behavior change needs unit tests; end-to-end behavior is covered by the integration
  tests in `tests/` which use a mock agent script (never the real cline).
- Build/test with:
  ```sh
  cargo build
  cargo test
  cargo fmt --check
  ```
- Do not add heavy dependencies without recording the reason as a new ADR below.

## Architecture Decision Records

### ADR-001 — TOML config file, path given on the CLI

The program is a daemon configured through a single TOML file; the only CLI argument is the
config file path (`clap`). Everything else (folders, agent command, behavior flags) lives in
the config, loaded with the `config` crate + `serde` derive.
*Consequence*: adding a knob usually means a new config field, not a new CLI flag.

### ADR-002 — Polling instead of filesystem event watching

The task folder is re-scanned on a short interval instead of using an event-based watcher
(e.g. `notify`).
*Reason*: fewer dependencies, deterministic behavior in tests, and the daemon is idle most of
the time anyway. *Consequence*: a new task is picked up within one poll interval.

### ADR-003 — Agent abstracted behind a trait

The core depends on a small `Agent` trait; `ClineAgent` (spawn a process, capture output,
check exit status) is the default implementation. The agent command and args are configurable,
with a `{prompt}` placeholder, so other agents can be used without code changes.
*Reason*: cline is only the current target; the daemon concept must stay agent-agnostic.

### ADR-004 — Prompt delivered through a temp file

Tasks are not passed inline on the command line. An improved copy of the task
(`<stem>-prompted.md`) is written to a temp file and the agent receives
`read instruction in @<full path>` as the prompt. Config flags `include_verify` /
`include_commit` append the corresponding ending instructions to that copy.
*Reason*: avoids shell quoting problems with long multi-line prompts and lets cline itself read
the instructions from a file.

### ADR-005 — Logging via tracing, RUST_LOG default, dedicated "agent" target

Logs use `tracing` + `tracing-subscriber`; when `RUST_LOG` is unset it defaults to `info`.
Captured agent output is logged line by line at `INFO` under the target `agent`, so agent
noise can be filtered independently. Task lifecycle logs (started/finished + duration) must
read like a human-readable progress report.

### ADR-006 — Failure stops the daemon

If the agent exits with an error status, the daemon logs the error and quits. Recovering and
continuing with the next task is deliberately out of scope for now.

### ADR-007 — Completed tasks are archived, not deleted

On success both the original task and the prompted copy are moved into the configurable
`completed_tasks` folder (the copy gets the `-prompted` suffix to avoid collisions).
*Reason*: keeps an auditable history of what ran, and removes the task from the input folder so
it is not picked up again.

### ADR-008 — Contracts defined apart from adapter implementations

Every trait the daemon core relies on (`Agent`, `Input`, `Output`) is defined in
`src/contracts/`, while the concrete implementations live in `src/adapters/` and are selected
at startup by a `kind` in the main config.

- `Input::poll()` provides work items (`Task { id, content }`) from any source — folder scan
  today, GitHub issues / Jira tickets later.
- `Output::finalize(task, artifacts)` performs the end-of-task side effects — the folder
  adapter moves the task file to the completed folder (what the runner used to call `archive`).
- The method names must not collide between the two traits, and must stay file-agnostic, so a
  single adapter (like the folder one) can implement both sides and non-file sources remain
  possible.

*Reason*: split the definitions from the supported implementations so new adapters can be
added without touching the core.

### ADR-009 — Adapters own their configuration; example configs in `config/`

The main config selects each adapter with a `kind` plus an *opaque* `config` table kept as a
raw `toml::Value` (`AdapterSpec`); the selected adapter deserializes it into its own
specialized struct (e.g. `FolderInputConfig`, `ClineAgentConfig`) at runtime via
`AdapterSpec::deserialize`.

*Reason*: every adapter needs different settings (a folder scan needs a folder, a GitHub
issues adapter would need a repository and a token) and the program should not know every
adapter schema. *Consequence*: the `config` crate is replaced by the `toml` crate directly,
because the adapter sections must be kept as typed-but-unmapped TOML values.

Prompt-level flags (`include_verify`, `include_commit`) moved to the top level of the main
config since they are not agent-specific.

Ready-to-paste example configs live in the `config/` folder of the repository: a full
`config/agent-driver.toml` plus one snippet per supported adapter in `config/adapters/`,
instead of relying only on the README which would grow with every new adapter.

### ADR-010 — Agents are selected per task; input/output are fixed at startup

The program can host several agents and input/output adapters, but only the **agent** can be
chosen at runtime. The input and output adapters are selected once from the main config and
never change while running; the agent, on the other hand, can be overridden *per task*.

A task markdown may open with a `---` delimited header declaring the agent to use:

```
---
agent-driver.agent: <name of a named agent>
---

TASK PROMPT
```

The daemon parses this header (in `core/header.rs`), **drops it** from the task before building
the prompted copy, and checks whether a specific agent was requested. Named agent alternatives
live in the `[agents.<name>]` sections of the main config (same `AdapterSpec` shape as the
default `[agent]`); a task without a header uses the default agent.

To support swapping agents, the `Agent` trait gained a `start`/`stop` pair (`prepare` was
renamed to `start`):

- **start** when the first task selects an agent, and again when a task switches to a different
  one that has not run yet;
- **stop** when the program quits, or when a task needs another agent (the current one is
  stopped before the requested one starts).

`ClineAgent` leaves `stop` empty (it holds no state between tasks). The runner keeps every agent
in one registry keyed by name and tracks which one is active, so switching is just a matter of
stopping the active agent and starting the requested one.

### ADR-011 — Contexts are fresh by default; the agent session is stored and restored opaquely

Each task runs in a **new agent context** by default; the global config can ask for the
opposite with `keep_context = true`.

Agents may report which session they ran a task in: cline prints a session summary whose `ID`
line (fallback the `Continue ... --id <id>` line) carries the session id to continue with. The
`Agent` contract exposes this through three methods around an opaque `SessionHandle`:

- `session()` — the session the agent ran its last task in (the core never interprets it);
- `clear_session()` — request a cleared (fresh) context, called when an agent starts and the
  config does not ask to keep the context;
- `restore_session(handle)` — request continuing that session, called when the handle was
  stored by the same agent and `keep_context` is set.

The session must survive restarts of the daemon, so the runner stores it at the end of every
successful task in `$HOME/.config/agent-driver/session.toml` — the *config* directory rather
than the cache one, because this state must persist and is user-level program state. The file
is a config fragment carrying the optional `previous_session` field, read at startup and
merged into the main config (loaded last, so it wins — the layering the `config` crate would
apply), which lets the program start with everything needed.

For the `cline` adapter, restoring runs the agent with a dedicated `restore_args` template
(default `["--thinking", "high", "--id", "{session}", "{prompt}"]`) instead of `args`, and the
session id is parsed from the captured output — so session tracking requires
`capture_output = true`. A stored session records the agent name that reported it and is only
restored for that agent; a failing restore is logged and falls back to a fresh context.