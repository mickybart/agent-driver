# 007 — Completed tasks are archived, not deleted

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

A finished task must leave the input folder so it is not picked up again, and there is
value in keeping an auditable history of what ran.

## Decision

On success both the original task and the prompted copy are moved into the configurable
`completed_tasks` folder (the copy gets the `-prompted` suffix to avoid collisions).

## Consequences

Keeps an auditable history of what ran, and removes the task from the input folder so it
is not picked up again.