# 010 — Agents are selected per task; input/output are fixed at startup

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

The program can host several agents and input/output adapters, but a task may want a
different agent than the default one. The input and output adapters, on the other hand,
are selected once from the main config and never change while running.

## Decision

Only the **agent** can be chosen at runtime, and can be overridden *per task*.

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

## Consequences

`ClineAgent` leaves `stop` empty (it holds no state between tasks). The runner keeps every agent
in one registry keyed by name and tracks which one is active, so switching is just a matter of
stopping the active agent and starting the requested one.