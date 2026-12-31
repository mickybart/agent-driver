# 006 — Failure stops the daemon

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

When the agent fails on a task, the daemon could either skip the task and continue, or
stop. Recovery and continuing with the next task is deliberately out of scope for now.

## Decision

If the agent exits with an error status, the daemon logs the error and quits.