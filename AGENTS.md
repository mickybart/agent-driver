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