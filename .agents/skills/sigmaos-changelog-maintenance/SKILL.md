---
name: sigmaos-changelog-maintenance
description: Maintain SigmaOS-changelog: rolling-release changelog management, CLI, tests, and SigmaOS fleet parity.
---

# SigmaOS-changelog Maintenance & Parity Skill

Use this skill whenever modifying `SigmaOS-changelog` code, manifests, tests, or documentation.

## 1. Source of Truth

- `COMPONENT.toml`, `STATUS.md`, `CHANGELOG.md`, `AGENTS.md`, `tools-sigmaos.sh`, and `wiki/`.
- Enforce `#![forbid(unsafe_code)]`, `GPL-3.0-or-later`, SigmaOS identity only, single `main` branch, and zero hardcoded secrets.

## 2. Mandatory Verification Gate

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```
