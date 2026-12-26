# AGENTS.md — SigmaOS-changelog

Machine-readable rules for AI agents working in this repository.

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- Single `main` branch; feature branches only for work needing tests,
  merged after tests pass.
- No `unsafe` code (crate has `#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Docs live in the GitHub Wiki; keep `docs/` minimal staging content.
- Follow SOLID, DRY, KISS, YAGNI; fail-fast errors; secure defaults.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.

## Debian / Mint Track (Stability & Packaging)

`SigmaOS-changelog` renders rolling-release entries as Debian
`debian/changelog` for package builds:

- [ ] Signed `.deb` publish into `trixie-sigmaos` overlay via
  `SigmaOS-pkgs-deb/scripts/publish-deb.sh`
- [ ] `render-debian` command wired into `tools-sigmaos.sh` (complete)
- [ ] CLI integration tests for `render-debian` invalid flags and
  non-zero exit codes (complete)
- [ ] Installed-system verification on clean trixie: `apt install
  sigmaos-changelog`; `piuparts` and `autopkgtest` green in CI

Validation rules (enforced by `render_debian_changelog`):

- Package: lowercase start, `a-z0-9`, `+-` `.` allowed after first char
- Version: `epoch:upstream-revision`, upstream starts with a digit
- Distribution: no `\n` `\r` `;`, alphanumeric `+-` `.` tokens
- Urgency: `low`, `medium`, `high`, `critical`, `emergency`
- Maintainer: `Name <email>` with `@` in email

Maintenance & R&D (Debian-like stability):

- Track Debian `debian/changelog` format changes across stable releases;
  keep `render_debian_changelog` output compatible with
  `dpkg-parsechangelog`.
- Maintain a compatibility matrix: every Debian changelog field vs.
  `dpkg-parsechangelog` acceptance, with validation edge cases.
- Regression watch: run `render-debian` output through
  `dpkg-parsechangelog` on every Debian point release in CI; record
  results in `wiki/Regression-matrix.md`.
- Research: reproducible changelog output for deterministic
  package-verification fixtures; deterministic `SOURCE_DATE_EPOCH`-aware
  date rendering.
