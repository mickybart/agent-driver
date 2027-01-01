# AGENTS.md

Instructions and architectural decisions for AI agents (and humans) working on this codebase.

## Working rules

- Keep the code review-friendly: small files, one concern per file, short functions. Do not
  pile logic into `main.rs`; add a focused module instead.
- Every behavior change needs unit tests; end-to-end behavior is covered by the integration
  tests in `tests/` which use a mock agent script (never the real cline).
- Build/test with:
  ```sh
  make build
  make test
  make fmt
  make deny
  ```
- The project is licensed **GPLv3-or-later** (see [LICENSE](LICENSE) and ADR-012). Every
  new Rust source file must start with the project's short GPLv3 copyright header, and any
  new dependency must use a license compatible with GPLv3 — `make deny` (cargo-deny)
  enforces it and fails on unreviewed licenses: review the license for GPL compatibility
  before adding it to the `deny.toml` allow list.
- End-to-end behavior against the real cline CLI is covered by the ignored e2e tests in
  `tests/e2e.rs` (run them with `make e2e`; cline must be configured beforehand).
- Do not add heavy dependencies without recording the reason as a new ADR in `docs/adr/`.

## Architecture Decision Records

Architectural decisions are recorded as one ADR per file in [`docs/adr/`](docs/adr/),
following the standard ADR layout: title, date, status, supersedes / superseded-by, then
context, decision and consequences. New decisions are added there as
`docs/adr/NNN-short-title.md` (next free number, status `Accepted`); when a decision
replaces an earlier one, mark the old ADR `Superseded by NNN` and set
`Supersedes: NNN` on the new one.

| ADR | Title | Status | Scope |
| --- | ----- | ------ | ----- |
| [001](docs/adr/001-toml-config-file.md) | TOML config file, path given on the CLI | Accepted | configuration, CLI |
| [002](docs/adr/002-polling-instead-of-fs-watching.md) | Polling instead of filesystem event watching | Accepted | task polling |
| [003](docs/adr/003-agent-behind-a-trait.md) | Agent abstracted behind a trait | Accepted | agent abstraction |
| [004](docs/adr/004-prompt-via-temp-file.md) | Prompt delivered through a temp file | Accepted | prompt building |
| [005](docs/adr/005-logging-via-tracing.md) | Logging via tracing, RUST_LOG default, dedicated "agent" target | Accepted | logging |
| [006](docs/adr/006-failure-stops-daemon.md) | Failure stops the daemon | Accepted | error handling |
| [007](docs/adr/007-archive-completed-tasks.md) | Completed tasks are archived, not deleted | Accepted | task lifecycle, archiving |
| [008](docs/adr/008-contracts-apart-from-adapters.md) | Contracts defined apart from adapter implementations | Accepted | contracts, adapters |
| [009](docs/adr/009-adapters-own-configuration.md) | Adapters own their configuration; example configs in `config/` | Accepted | adapter configuration |
| [010](docs/adr/010-agents-selected-per-task.md) | Agents are selected per task; input/output are fixed at startup | Accepted | agent selection |
| [011](docs/adr/011-optional-sandbox-via-docker-container.md) | Optional sandbox running the agent in a docker compatible container | Accepted | sandbox, isolation |
| [012](docs/adr/012-gplv3-license.md) | GPLv3 license and cargo-deny enforcement | Accepted | license, verification |

