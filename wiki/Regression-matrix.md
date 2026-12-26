# SigmaOS-changelog — Regression Matrix

Regression watch results for Debian point-release compatibility testing.

## Purpose

Track `render-debian` output compatibility with `dpkg-parsechangelog` across
Debian point releases. Results are recorded here after each CI run.

## Test Matrix

| Debian Point Release | dpkg-parsechangelog | render-debian Output | Status | CI Run |
|---|---|---|---|---|
| trixie 13.1 | pending | pending | — | — |
| trixie 13.2 | pending | pending | — | — |
| trixie 13.3 | pending | pending | — | — |
| trixie 13.4 | pending | pending | — | — |
| trixie 13.5 | pending | pending | — | — |

## Validation Rules Tested

- Package name: lowercase start, `a-z0-9`, `+-` `.` after first char
- Version: `epoch:upstream-revision`, upstream starts with digit
- Distribution: no `\n` `\r` `;`, alphanumeric `+-` `.` tokens
- Urgency: `low`, `medium`, `high`, `critical`, `emergency`
- Maintainer: `Name <email>` with `@` in email

## Failure Categories

| Category | Description | Example |
|---|---|---|
| invalid_package | Package name fails validation | `Bad_Package` |
| invalid_urgency | Urgency not in allowed set | `urgent` |
| missing_maintainer | No maintainer specified | omitted flag |
| empty_changelog | No entries to render | no versions added |
| invalid_version | Version not Debian-compliant | `1.0.0.0` |

## How to Record Results

After each CI run against a Debian point release:

1. Run `cargo test --test cli_test` to verify `render-debian` behavior
2. Run `render-debian --package sigmaos-changelog --distribution trixie --urgency medium --maintainer "SigmaOS Maintainers <sigmaos@example.com>"` 
3. Pipe output through `dpkg-parsechangelog` to verify acceptance
4. Add a row to the Test Matrix above
5. Commit and push to `main`

## See Also

- [Home](Home.md) — component overview
- [AGENTS.md](../AGENTS.md) — engineering rules
- [STATUS.md](../STATUS.md) — current state dashboard
