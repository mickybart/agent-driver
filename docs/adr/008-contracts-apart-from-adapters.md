# 008 — Contracts defined apart from adapter implementations

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

The daemon core must not be tied to the concrete supported implementations: new task
sources (GitHub issues / Jira tickets) and new adapters should be addable without touching
the core.

## Decision

Every trait the daemon core relies on (`Agent`, `Input`, `Output`) is defined in
`src/contracts/`, while the concrete implementations live in `src/adapters/` and are
selected at startup by a `kind` in the main config.

- `Input::poll()` provides work items (`Task { id, content }`) from any source — folder scan
  today, GitHub issues / Jira tickets later.
- `Output::finalize(task, artifacts)` performs the end-of-task side effects — the folder
  adapter moves the task file to the completed folder (what the runner used to call `archive`).
- The method names must not collide between the two traits, and must stay file-agnostic, so a
  single adapter (like the folder one) can implement both sides and non-file sources remain
  possible.

## Consequences

Splitting the definitions from the supported implementations lets new adapters be added
without touching the core.