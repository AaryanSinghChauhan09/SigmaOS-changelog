# SigmaOS-sosreport Component Wiki

System diagnostics and reporting tool for SigmaOS — collects system information, logs, and configuration for troubleshooting

## Overview

SigmaOS-sosreport is a SigmaOS component. **Language:** rust · **Tier:** 2 · **Stability:** beta

**Provides:** `sosreport`, `sigmaos-sosreport`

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

**Next milestone:** log redaction + remote upload support

## Debian-Track Readiness (Debian/Mint-style stability)

Collected tarballs attach cleanly to the Debian-edition `sigmaos-doctor`
support flow, and the tool runs inside a live-build chroot / `sbuild`
schroot without hardcoded host paths:

- [ ] Collected tarballs attach cleanly to the Debian-edition support/`sigmaos-doctor` flow.
- [ ] No hardcoded host paths; runs inside live-build chroot and `sbuild` schroot.
- [ ] Debian-edition `.deb` packaging verified lintian-clean via `scripts/build-deb.sh`.

## Maintenance & R&D (Debian-like stability)

- Track upstream diagnostic-collector behavior for Debian point releases and backport safe collection semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every sosreport plugin vs. reference behavior, with exit-code fidelity notes.
- Regression watch: run collection tests on every Debian point release in CI; record results in `wiki/Regression-matrix.md`.
- Research: reproducible tarball output (deterministic timestamps, ordering) for bit-identical diagnostic archives across rebuilds.

## See Also

- [Home](Home.md)
- [SigmaOS connector](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet registry and hub

---

*This page summarizes registry metadata; implementation details are established from the component repository's source, CI, and release evidence.*
