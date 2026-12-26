# Changelog

## [Unreleased]

### Added

- Debian `debian/changelog` rendering (`render-debian` command) with package/version/distribution/urgency/maintainer validation
- `tools-sigmaos.sh debian` command for interconnect rendering
- CLI integration tests for `render-debian` (invalid flags, missing maintainer, empty changelog, non-zero exit codes, `--json` output)
- `[contract]` and `[maturity]` sections in `COMPONENT.toml` (provides, depends_on, maturity, test_evidence, next_milestone)

### Changed

- `STATUS.md`: fixed outdated dirty-paths/maturity info, added `Last Inspected` date, Debian/Mint track readiness gates
- `AI-AGENT-STATUS.md`: updated test count (15 passing), CI workflows (2), working tree state
- `README.md`: added Debian/Mint track section, packaging readiness checklist, validation rules table
- `wiki/Home.md`: added component contract table, CLI commands table, validation rules table, Maintenance & R&D section

## [0.1.0] - 2026-12-02

### Added

- Initial SigmaOS SigmaOS-changelog component
