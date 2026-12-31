# 011 — Contexts are fresh by default; the agent session is stored and restored opaquely

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

Each task runs in a **new agent context** by default, but some agents report which session
they ran a task in (cline prints a session summary whose `ID` line — fallback the
`Continue ... --id <id>` line — carries the session id to continue with), and the session
must survive restarts of the daemon.

## Decision

The default is a fresh context per task; the global config can ask for the opposite with
`keep_context = true`.

The `Agent` contract exposes the session through three methods around an opaque
`SessionHandle`:

- `session()` — the session the agent ran its last task in (the core never interprets it);
- `clear_session()` — request a cleared (fresh) context, called when an agent starts and the
  config does not ask to keep the context;
- `restore_session(handle)` — request continuing that session, called when the handle was
  stored by the same agent and `keep_context` is set.

The runner stores the session at the end of every successful task in
`$HOME/.config/agent-driver/session.toml` — the *config* directory rather than the cache
one, because this state must persist and is user-level program state. The file is a config
fragment carrying the optional `previous_session` field, read at startup and merged into the
main config (loaded last, so it wins — the layering the `config` crate would apply), which
lets the program start with everything needed.

For the `cline` adapter, restoring runs the agent with a dedicated `restore_args` template
(default `["--thinking", "high", "--id", "{session}", "{prompt}"]`) instead of `args`, and the
session id is parsed from the captured output.

## Consequences

- Session tracking requires `capture_output = true` for the `cline` adapter.
- A stored session records the agent name that reported it and is only restored for that
  agent; a failing restore is logged and falls back to a fresh context.