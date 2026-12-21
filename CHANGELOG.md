# Changelog

## Unreleased

### Added

- ship changelog.Debian.gz in .deb payload (2026-12-20, `5e02726`)
- Debian version ordering + dpkg-parsechangelog round-trip test (2026-12-20, `2629551`)
- pack sigmaos-changelog as a Debian binary .deb (2026-12-19, `97f4966`)
- add Debian source packaging for sigmaos-changelog (2026-12-19, `a3bc707`)
- add dpkg-parsechangelog-compatible render-debian command and tests (2026-12-18, `664fa24`)
- add get/stats commands and --json output (2026-12-10, `82b6963`)

### Fixed

- strip ELF payload and repair changelog test (2026-12-20, `a1ec114`)
- reference common-licenses/GPL-3 in copyright (2026-12-20, `a99eb91`)

### Changed

- autopkgtest smoke test (Phase 2.5) (2026-12-20, `e95ef85`)
- SigmaOS-lintian overrides and .dsc/.changes checks (2026-12-15, `c184830`)
- SigmaOS-equivs maintainer scripts and Multi-Arch (2026-12-15, `19f4018`)
- SigmaOS-apt-cacher CacheStore, offline mode, and import/export (2026-12-15, `940278c`)
- SigmaOS-dpkg-parsechangelog perl-warn parity & wiki sync (2026-12-15, `1cae027`)
- SigmaOS-dpkg-shlibdeps parity port & wiki sync (2026-12-15, `6ca2c62`)
- note SigmaOS.wiki umbrella sync (2026-12-15, `4af13bf`)
- SigmaOS-dpkg-query parity rewrite & wiki sync (2026-12-15, `69e83f7`)
- SigmaOS-dpkg-split implementation & publication (2026-12-15, `a750ed5`)
- SigmaOS-hexdump completion & publication (2026-12-14, `49ebdd7`)
- fleet AI-AGENT-STATUS sweep complete — 1,811 repos synced (2026-12-14, `fd13ca0`)
- SigmaOS-dpkg-query completion + fleet AI-AGENT-STATUS sweep (2026-12-10, `4cfcdd9`)
- batch dpkg-* test expansion complete — 10 repos deepened (2026-12-10, `bc913e8`)
- dpkg-buildpackage test expansion (10 tests) (2026-12-10, `606f080`)
- fleet test coverage deepening — dpkg-shlibs 26 tests, dpkg-genchanges 14 tests (2026-12-10, `f26443a`)
