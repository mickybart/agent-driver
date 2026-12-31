# 004 — Prompt delivered through a temp file

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

Tasks can be long and multi-line; passing them inline on the command line leads to shell
quoting problems.

## Decision

Tasks are not passed inline on the command line. An improved copy of the task
(`<stem>-prompted.md`) is written to a temp file and the agent receives
`read instruction in @<full path>` as the prompt. Config flags `include_verify` /
`include_commit` append the corresponding ending instructions to that copy.

## Consequences

Avoids shell quoting problems with long multi-line prompts and lets cline itself read the
instructions from a file.