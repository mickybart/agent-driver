# 009 — Adapters own their configuration; example configs in `config/`

- **Date:** 2026-12-31
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

Every adapter needs different settings (a folder scan needs a folder, a GitHub issues
adapter would need a repository and a token) and the program should not know every adapter
schema. The README would also grow with every new adapter if examples only lived there.

## Decision

The main config selects each adapter with a `kind` plus an *opaque* `config` table kept as a
raw `toml::Value` (`AdapterSpec`); the selected adapter deserializes it into its own
specialized struct (e.g. `FolderInputConfig`, `ClineAgentConfig`) at runtime via
`AdapterSpec::deserialize`.

Because the adapter sections must be kept as typed-but-unmapped TOML values, the `config`
crate is replaced by the `toml` crate directly — this amends the loading mechanism of
[ADR-001](001-toml-config-file.md), whose decision (single TOML file selected on the CLI)
stands.

Prompt-level flags (`include_verify`, `include_commit`) moved to the top level of the main
config since they are not agent-specific.

Ready-to-paste example configs live in the `config/` folder of the repository: a full
`config/agent-driver.toml` plus one snippet per supported adapter in `config/adapters/`,
instead of relying only on the README.

## Consequences

Adapters can evolve their own configuration without the core knowing about it.