# SigmaOS-upower

Power management daemon for SigmaOS — battery, power source, and device power monitoring

## Overview

`SigmaOS-upower` — Power management daemon for SigmaOS — battery, power source, and device power monitoring. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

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

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
