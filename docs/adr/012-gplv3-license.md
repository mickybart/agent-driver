# 012 — GPLv3 license and cargo-deny enforcement

- **Date:** 2027-01-01
- **Status:** Accepted
- **Supersedes:** —
- **Superseded-by:** —

## Context

The project had no license. Every source file of `agent-driver` is meant to stay free
software, and new dependencies must not silently introduce licenses incompatible with the
project's distribution terms.

## Decision

`agent-driver` is licensed under the **GNU General Public License, version 3 or later**
(`GPL-3.0-or-later`), with the full official text in [`LICENSE`](../../LICENSE) (from
<https://www.gnu.org/licenses/gpl-3.0.txt>) and the short copyright header at the top of
every Rust source file.

**cargo-deny** (`deny.toml`, run with `make deny` / `cargo deny check`) is part of the
regular verification of the code, next to `make build`, `make test`, `make fmt` and
`make lint`. Its license allow list intentionally contains only the licenses actually in
use by the current dependencies (Apache-2.0, Apache-2.0 WITH LLVM-exception, BSL-1.0,
MIT, Unicode-3.0, Unlicense — all compatible with GPLv3), so any new license has to be
reviewed for GPL compatibility and added explicitly.

## Consequences

Every Rust file starts with the `agent-driver` GPLv3 copyright header. Adding a
dependency with a license outside the allow list fails `make deny` until its GPL
compatibility is reviewed (and the allow list updated), and heavy dependencies still
require an ADR as before.