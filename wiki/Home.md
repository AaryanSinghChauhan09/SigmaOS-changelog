# SigmaOS-changelog

Changelog management for rolling releases + dpkg-parsechangelog-valid debian/changelog emission in Debian version order

**Status:** Implemented · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-changelog`
- **Depends on:** none declared
- **Test evidence:** `GitHub Actions CI workflow present (.github/workflows)`

## Overview

SigmaOS changelog management for rolling releases.

## Features

- Version entry management with categorized changes (added, changed, deprecated, removed, fixed, security)
- Markdown rendering for release notes
- JSON persistence at `$XDG_STATE_HOME/sigmaos/changelog.json` — written atomically (temp file + rename) with owner-only `0600` permissions

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Usage

```bash
sigmaos-changelog add 2024.12.01
sigmaos-changelog get 2024.12.01
sigmaos-changelog list
sigmaos-changelog render
sigmaos-changelog render-debian sigmaos-changelog \
  --suite trixie-sigmaos --urgency medium \
  --maintainer "SigmaOS Maintainers" --email maintainers@sigmaos.org
sigmaos-changelog path
sigmaos-changelog stats
```

Common flag: `--json` for machine-readable output.

`render-debian` emits `debian/changelog`-format stanzas in proper Debian
version order (epoch/upstream/revision, `~` lowest) — verified against
real `dpkg-parsechangelog` in tests.

## Debian packaging

`debian/` contains source-package metadata for building `sigmaos-changelog`
as a `.deb` with `dh-cargo` against packaged Rust crates. The intended gate
is `sbuild` on Debian trixie plus `lintian`/`piuparts`; local `cargo` gates
above remain the Rust verification path.

For the SigmaOS Debian overlay, `scripts/build-deb.sh` packs the compiled
binary directly with `dpkg-deb` (version taken from `debian/changelog`):

```sh
scripts/build-deb.sh --debug --output=dist   # fast debug build
scripts/build-deb.sh                         # release build → dist/
```

The resulting `dist/sigmaos-changelog_<version>_<arch>.deb` is validated
by `tests/build-deb.sh` and can be published into the `trixie-sigmaos`
reprepro suite via `SigmaOS-pkgs-deb/scripts/publish-deb.sh`.

## License

GPL-3.0-or-later

## What's next

- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

Related SigmaOS **System** repositories:

- [SigmaOS-arch-install-scripts](https://github.com/AaryanSinghChauhan09/SigmaOS-arch-install-scripts) — Arch Linux installer
- [SigmaOS-pacstrap](https://github.com/AaryanSinghChauhan09/SigmaOS-pacstrap) — Pacstrap wrapper
- [SigmaOS-chroot](https://github.com/AaryanSinghChauhan09/SigmaOS-chroot) — Arch chroot management

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-changelog)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
