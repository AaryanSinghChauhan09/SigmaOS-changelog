# SigmaOS Changelog

SigmaOS changelog management for rolling releases.

## Features

- Version entry management with categorized changes (added, changed, deprecated, removed, fixed, security)
- Markdown rendering for release notes
- Debian `debian/changelog` rendering for package builds (`render-debian`)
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
sigmaos-changelog add 1.2.3-1
sigmaos-changelog item 1.2.3-1 added "Emit Debian changelog format"
sigmaos-changelog item 1.2.3-1 fixed "Validate maintainer identity"
sigmaos-changelog list
sigmaos-changelog render
sigmaos-changelog render-debian --maintainer "SigmaOS Maintainers <sigmaos@example.com>"
sigmaos-changelog path
```

`render-debian` accepts `--package`, `--distribution`, `--urgency`, and
`--maintainer`; package/distribution/urgency default to `sigmaos-changelog`,
`UNRELEASED`, and `medium`. Maintainer can also come from
`SIGMAOS_DEBIAN_MAINTAINER`.

## License

GPL-3.0-or-later

## See Also

Related SigmaOS **System** repositories:

- [SigmaOS-arch-installer](../SigmaOS-arch-installer/README.md) — Arch Linux installer
- [SigmaOS-pacstrap](../SigmaOS-pacstrap/README.md) — Pacstrap wrapper
- [SigmaOS-arch-chroot](../SigmaOS-arch-chroot/README.md) — Arch chroot management
