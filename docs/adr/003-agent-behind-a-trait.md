# 003 — Agent abstracted behind a trait

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

Cline is only the current agent target; the daemon concept must stay agent-agnostic.

## Decision

The core depends on a small `Agent` trait; `ClineAgent` (spawn a process, capture output,
check exit status) is the default implementation. The agent command and args are
configurable, with a `{prompt}` placeholder, so other agents can be used without code
changes.