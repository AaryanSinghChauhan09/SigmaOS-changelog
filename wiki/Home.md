# SigmaOS-changelog

SigmaOS rolling-release and Debian-compatible changelog CLI (`#![forbid(unsafe_code)]`, `GPL-3.0-or-later`).

## Capabilities

- Rolling JSON state store (`0600` atomic sibling-temp-file + rename) and Markdown renderer (`add`, `get`, `list`, `render`, `path`, `stats`, `--json`).
- Debian `debian/changelog` emitter (`render-debian <package> [--suite S] [--urgency U] [--maintainer M] [--email E] [--json]`) validated for `dpkg-parsechangelog` compatibility.

## Verification

- `cargo fmt --all -- --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo test --offline` (3 unit + 8 integration tests in `tests/integration_test.rs`)

## Roadmap

- Integrate `render-debian` into `SigmaOS-pkgs/debian/` release automation.
