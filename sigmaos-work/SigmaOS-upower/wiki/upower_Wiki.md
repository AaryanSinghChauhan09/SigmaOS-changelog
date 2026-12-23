# SigmaOS-upower Component Wiki

Power management daemon for SigmaOS — battery, power source, and device power monitoring

## Overview

SigmaOS-upower is a SigmaOS component. **Language:** rust · **Tier:** 2 · **Stability:** beta

**Provides:** `upower`, `sigmaos-upower`

**Depends on:** (none)

**License:** GPL-3.0-or-later · **Maturity:** Implemented

**Test evidence:** cargo test

## Engineering principles

SigmaOS components follow fleet-wide rules: single responsibility,
fail-fast errors, secure defaults, SOLID/GRASP, DRY/KISS/YAGNI,
AAA + FIRST testing, SigmaOS identity only, GPL-3.0-or-later, and
`#![forbid(unsafe_code)]` outside kernel/driver modules.

## Development & verification

Run the build/test/lint gates before committing:

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

See `AGENTS.md` and `COMPONENT.toml` for the full contract and agent rules.

## Roadmap

**Next milestone:** udev integration + suspend/hibernate hooks

## Debian-Track Readiness (Debian/Mint-style stability)

Power-device telemetry feeds the Debian-edition `sigmaos-doctor` health
checks (laptop lid/suspend resume), and the daemon runs inside a
live-build chroot / `sbuild` schroot without hardcoded host sysfs paths:

- [ ] Power-device telemetry feeds the Debian-edition `sigmaos-doctor` health checks (laptop lid/suspend resume).
- [ ] Runs inside live-build chroot and `sbuild` schroot without hardcoded host sysfs paths.

## Maintenance & R&D (Debian-like stability)

- Track upstream power-daemon behavior for Debian point releases and backport safe telemetry semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every power-device type/state vs. reference behavior, with exit-code fidelity notes.
- Regression watch: run enumeration/dump tests on every Debian point release in CI; record results in `wiki/Regression-matrix.md`.
- Research: reproducible power-report output for consistent support-ticket diagnostics.

## See Also

- [Home](Home.md)
- [SigmaOS connector](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet registry and hub

---

*This page summarizes registry metadata; implementation details are established from the component repository's source, CI, and release evidence.*
