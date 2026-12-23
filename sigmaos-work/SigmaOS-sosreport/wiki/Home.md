# SigmaOS-sosreport

System diagnostics and reporting tool for SigmaOS — collects system information, logs, and configuration for troubleshooting

## Overview

`SigmaOS-sosreport` — System diagnostics and reporting tool for SigmaOS — collects system information, logs, and configuration for troubleshooting. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## Debian-Track Readiness (Debian/Mint-style stability)

Collected tarballs attach cleanly to the Debian-edition `sigmaos-doctor`
support flow, and the tool runs inside a live-build chroot / `sbuild`
schroot without hardcoded host paths:

- [ ] Collected tarballs attach cleanly to the Debian-edition support/`sigmaos-doctor` flow.
- [ ] No hardcoded host paths; runs inside live-build chroot and `sbuild` schroot.

## Maintenance & R&D (Debian-like stability)

- Track upstream diagnostic-collector behavior for Debian point releases and backport safe collection semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every sosreport plugin vs. reference behavior, with exit-code fidelity notes.
- Regression watch: run collection tests on every Debian point release in CI; record results in `wiki/Regression-matrix.md`.
- Research: reproducible tarball output (deterministic timestamps, ordering) for bit-identical diagnostic archives across rebuilds.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
