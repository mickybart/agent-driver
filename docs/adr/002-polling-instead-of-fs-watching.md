# 002 — Polling instead of filesystem event watching

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

New tasks arrive as files dropped into the task folder. Detecting them requires either an
event-based watcher (e.g. `notify`) or periodic re-scanning.

## Decision

The task folder is re-scanned on a short interval instead of using an event-based watcher.

## Consequences

Fewer dependencies, deterministic behavior in tests, and the daemon is idle most of the
time anyway. A new task is picked up within one poll interval.