# 005 — Logging via tracing, RUST_LOG default, dedicated "agent" target

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

The daemon is a long-running process whose activity (task lifecycle, agent output) must be
observable, and agent output should be filterable independently from the daemon's own logs.

## Decision

Logs use `tracing` + `tracing-subscriber`; when `RUST_LOG` is unset it defaults to `info`.
Captured agent output is logged line by line at `INFO` under the target `agent`, so agent
noise can be filtered independently.

## Consequences

Task lifecycle logs (started/finished + duration) must read like a human-readable progress
report.