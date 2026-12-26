# SigmaOS-changelog

SigmaOS changelog management for rolling releases

## Overview

`SigmaOS-changelog` is a SigmaOS component repository. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

- **Provides:** `sigmaos-changelog`, `debian-changelog-rendering`
- **Depends on:** (none)
- **Maturity:** Beta
- **Test evidence:** 15 unit/integration tests passing
- **Next milestone:** CLI JSON output standardization and manpages

## Debian Packaging Output

`SigmaOS-changelog` can render its rolling-release entries as a Debian
`debian/changelog` file for package builds:

```bash
sigmaos-changelog add 1.2.3-1
sigmaos-changelog item 1.2.3-1 added "Emit Debian changelog format"
sigmaos-changelog item 1.2.3-1 fixed "Validate maintainer identity"
sigmaos-changelog render-debian \
  --package sigmaos-changelog \
  --distribution UNRELEASED \
  --urgency medium \
  --maintainer "SigmaOS Maintainers <sigmaos@example.com>"
```

The renderer validates package names, Debian versions, distributions,
urgencies, and maintainer identity before emitting output accepted by
`dpkg-parsechangelog`.

### Validation rules

| Field | Rule |
|-------|------|
| Package | lowercase start, `a-z0-9`, `+-` `.` allowed after first char |
| Version | `epoch:upstream-revision`, upstream starts with a digit |
| Distribution | no `\n` `\r` `;`, alphanumeric `+-` `.` tokens |
| Urgency | `low`, `medium`, `high`, `critical`, `emergency` |
| Maintainer | `Name <email>` with `@` in email |

## CLI Commands

| Command | Purpose |
|---------|---------|
| `add <version>` | Add a new version entry |
| `item <version> <category> <text>` | Add a categorized change item |
| `get <version>` | Show one version entry |
| `list` | List all versions (newest first) |
| `render` | Render changelog as markdown |
| `render-debian` | Render Debian changelog format |
| `path` | Show state file path |
| `stats` | Summary statistics |

All commands support `--json` for machine-readable output.

## New SigmaOS Components Added

The following missing components were added to close the gap vs. Debian and
related Linux distributions. Each lives in its own repository under
`sigmaos-work/` with a `COMPONENT.toml` manifest, `AGENTS.md`, `tools-sigmaos.sh`,
GitHub Wiki page, CI workflow, and full AAA test suite:

| Component | Purpose | Provides | Lang | Tests |
|-----------|---------|----------|------|-------|
| SigmaOS-fwupd | Firmware update daemon | `fwupd`, `sigmaos-fwupd` | Rust | 9 passing |
| SigmaOS-netplan | Declarative network config | `netplan`, `sigmaos-netplan` | Rust | 15 passing |
| SigmaOS-upower | Power management daemon | `upower`, `sigmaos-upower` | Rust | 9 passing |
| SigmaOS-sosreport | System diagnostics collector | `sosreport`, `sigmaos-sosreport` | Rust | 12 passing |
| SigmaOS-openssh | SSH client & server | `ssh`, `sshd`, `scp`, `sftp` | Rust | 10 passing |

## Maintenance & R&D (Debian-like stability)

- Track Debian `debian/changelog` format changes across stable releases;
  keep `render_debian_changelog` output compatible with `dpkg-parsechangelog`.
- Maintain a compatibility matrix: every Debian changelog field vs.
  `dpkg-parsechangelog` acceptance, with validation edge cases.
- Regression watch: run `render-debian` output through `dpkg-parsechangelog`
  on every Debian point release in CI; record results in
  `wiki/Regression-matrix.md`.
- Research: reproducible changelog output for deterministic
  package-verification fixtures; deterministic `SOURCE_DATE_EPOCH`-aware
  date rendering.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers
