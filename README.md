# SigmaOS-changelog

SigmaOS changelog management for rolling releases.

## Features

- Version entry management with categorized changes (added, changed, deprecated, removed, fixed, security)
- Markdown rendering for release notes
- Debian `debian/changelog` rendering for package builds (`render-debian`)
- JSON persistence at `$XDG_STATE_HOME/sigmaos/changelog.json` — written atomically (temp file + rename) with owner-only `0600` permissions
- `--json` machine-readable output on all commands
- Deterministic exit codes (0 success, 1 error, 2 usage)

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Usage

```bash
sigmaos-changelog add 1.2.3-1
sigmaos-changelog item 1.2.3-1 added "Emit Debian changelog format"
sigmaos-changelog item 1.2.3-1 fixed "Validate maintainer identity"
sigmaos-changelog list
sigmaos-changelog render
sigmaos-changelog render-debian --maintainer "SigmaOS Maintainers <sigmaos@example.com>"
sigmaos-changelog path
```

`render-debian` accepts `--package`, `--distribution`, `--urgency`, and `--maintainer`; package/distribution/urgency default to `sigmaos-changelog`, `UNRELEASED`, and `medium`. Maintainer can also come from `SIGMAOS_DEBIAN_MAINTAINER`.

## Debian / Mint Track (Stability & Packaging)

`SigmaOS-changelog` renders rolling-release entries as a Debian `debian/changelog` file for package builds. Output is validated against `dpkg-parsechangelog` acceptance rules before emission.

- Package name validation (lowercase, digits, `+-` `.` after first char)
- Debian version validation (epoch:upstream-revision format)
- Distribution validation (no newlines/semicolons, alphanumeric tokens)
- Urgency validation (low|medium|high|critical|emergency)
- Maintainer validation (`Name <email>` format with `@`)

Packaging readiness:

- [ ] Signed `.deb` publish into `trixie-sigmaos` overlay via `SigmaOS-pkgs-deb`
- [ ] `apt install sigmaos-changelog` verified on clean trixie (piuparts + autopkgtest)
- [ ] `render-debian` output passes `dpkg-parsechangelog` in CI on every Debian point release

## License

GPL-3.0-or-later

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers
- [wiki/Home.md](wiki/Home.md) — full component documentation
