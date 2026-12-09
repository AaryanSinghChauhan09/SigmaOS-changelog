# AGENTS.md — SigmaOS-dpkg-buildflags

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- `dpkg-buildflags`-compatible port (perl dpkg 1.22.6): vendor feature
  tables (Debian/Ubuntu/Devuan/Default), Dpkg::Arch tuple tables,
  buildflags.conf parsing, DEB_* env overrides, --get/--origin/--status/
  --query/--query-features/--list/--export/--dump actions.
- Fidelity target: byte-identical stdout/stderr/exit codes vs real
  `dpkg-buildflags`, including `$!`/`$?` die-exit quirks, perl warning
  line numbers, and the EOF-readline `$!` reset.
