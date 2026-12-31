# 001 — TOML config file, path given on the CLI

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

The program is a daemon driven by configuration: folders, the agent command and behavior
flags all need to be set, and the same set of knobs grows over time. Passing all of them as
CLI arguments would be verbose and awkward.

## Decision

The program is configured through a single TOML file; the only CLI argument is the config
file path (`clap`). Everything else (folders, agent command, behavior flags) lives in the
config.

## Consequences

Adding a knob usually means a new config field, not a new CLI flag.

*Note: the config loading mechanism was later changed by
[ADR-009](009-adapters-own-configuration.md) (the `config` crate replaced by the `toml`
crate); the decision to use a single TOML file selected on the CLI is unchanged.*