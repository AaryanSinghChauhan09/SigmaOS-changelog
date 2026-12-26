# SigmaOS — Improvement Suggestions & Roadmap

This document consolidates suggestions for further improving the SigmaOS project
and related repos by https://github.com/AaryanSinghChauhan09, taking inspiration
from Debian and Linux Mint for stability, maintainability, and AI-agent
readiness.

---

## 1. Completed Work (This Session)

| Area | Repos | Status |
|---|---|---|
| AGENTS.md — Debian/Mint track with stability gates | 15 repos | ✅ Done |
| README.md — Debian/Mint packaging readiness | 15 repos | ✅ Done |
| STATUS.md — Dated, maturity, Debian/Mint readiness | 15 repos | ✅ Done |
| wiki/Home.md — Component contract, validation rules | 15 repos | ✅ Done |
| wiki/*_Wiki.md — Engineering principles, Debian/Mint track | 11 repos | ✅ Done |
| wiki/Regression-matrix.md — Debian point-release tracking | 15 repos | ✅ Done |
| COMPONENT.toml — Complete `[contract]` + `[maturity]` | Top-level | ✅ Done |
| CHANGELOG.md — Unreleased section with all changes | Top-level | ✅ Done |
| AI-AGENT-STATUS.md — Current state for all work/ repos | 11 repos | ✅ Done |
| sigmaos-work/wiki/ — Distro pages with dates + R&D | 6 files | ✅ Done |
| tests/cli_test.rs — 8 CLI integration tests | Top-level | ✅ Done |
| tools-sigmaos.sh — `debian` command | Top-level | ✅ Done |

---

## 2. Immediate Next Steps (0–30 days)

### 2.1 GitHub Wiki Sync

All `wiki/` pages are staged locally but need to be pushed to the GitHub Wiki
remotes (`<repo>.wiki.git`). Per the `sigmaos-fleet-and-wiki-sync` skill:

```sh
# For each repo, push wiki content to the .wiki.git remote
git remote add wiki https://github.com/AaryanSinghChauhan09/<repo>.wiki.git
git push wiki main:master
```

**Priority:** High — the objective explicitly asks to "use skills to improve
github wiki of all github repos."

### 2.2 Signed `.deb` Publishing

Every repo's Debian/Mint track section lists a pending item:
> Signed `.deb` publish into `trixie-sigmaos` via `SigmaOS-pkgs-deb/scripts/publish-deb.sh`

This requires:
- Maintainer GPG key custody (`SIGMAOS_DEB_SIGN_KEY` from CI secrets)
- `trixie-sigmaos` reprepro suite configuration
- `sigmaos-archive-keyring.gpg` and `sigmaos-debian-trixie.sources` files

**Priority:** High — blocks end-to-end `apt install sigmaos-*` verification.

### 2.3 Installed-System Verification on Clean Trixie

Each repo needs:
- `apt install sigmaos-<name>` on clean `debian:trixie-slim`
- `piuparts` install/upgrade/purge checks
- `autopkgtest` smoke tests (`--help`, `--json`, deterministic exit codes)

**Priority:** High — required for Debian-like stability.

### 2.4 Regression Watch in CI

The `wiki/Regression-matrix.md` files are created but empty. CI needs to:
- Run each component against Debian `coreutils` reference on every trixie point release
- Record byte-identical results in the matrix
- Fail CI on regression

**Priority:** Medium — enables ongoing stability monitoring.

---

## 3. Medium-Term Improvements (1–3 months)

### 3.1 Shell Completions and Manpages

Roadmap item 3: "Publish shell completions, manpages, and clean `wiki/` documentation."

- Add `clap_complete` for bash/zsh/fish completions
- Add `clap_mangen` for man page generation
- Ship man pages in `.deb` packages

**Priority:** Medium — improves CLI usability and packaging quality.

### 3.2 `--json` Output Standardization

Roadmap item 1: "Standardize `--json` + human CLI output, deterministic exit codes."

- Ensure all CLI tools emit consistent `--json` schema
- Deterministic exit codes: 0 success, 1 error, 2 usage
- Add `--dry-run` for destructive operations (rm, etc.)

**Priority:** Medium — enables scripting and automation.

### 3.3 Cross-Repo Interconnect Testing

The `tools-sigmaos.sh` interconnect tool should be tested across repos:
- `tools-sigmaos.sh check` verifies all `depends_on` resolve
- `tools-sigmaos.sh test` runs `cargo test` in each repo
- `tools-sigmaos.sh build` runs `cargo build --release` in each repo

**Priority:** Medium — improves fleet-wide CI consistency.

### 3.4 `make verify` in SigmaOS Hub

When `[contract]` fields change, run `make verify` in `sigmaos-work/SigmaOS/`
to keep `COMPONENTS.toml` and `CONSOLIDATION.toml` accurate.

**Priority:** Low — registry consistency.

---

## 4. Long-Term R&D (3–6 months)

### 4.1 Reproducible Builds

- Record `SOURCE_DATE_EPOCH` for all packaged artifacts
- Commit lockfiles (`Cargo.lock`) for reproducible dependency resolution
- Byte-for-byte identical ISO builds (already documented in sigmaos-work/wiki/debian.md)

### 4.2 Debian Point-Release Regression Testing

- Automated CI matrix testing against trixie 13.1, 13.2, 13.3, 13.4, 13.5
- Record results in `wiki/Regression-matrix.md`
- Alert on any byte-identical regression

### 4.3 Mint-Parity Components

The sigmaos-work/wiki/mint.md documents Mint-parity components:
- `sigmaos-mintupdate`, `sigmaos-mintsources`, `sigmaos-mintbackup`
- `sigmaos-mintstick`, `sigmaos-mintlocale`, `sigmaos-mint-drivers`
- `sigmaos-welcome`, `sigmaos-doctor`

These need the same documentation treatment as the coreutils components.

### 4.4 Security Audits

- `cargo audit` in all CI workflows (per sigmaos-engineering-principles-extended)
- No hardcoded secrets audit across all repos
- Fail-closed security defaults verification

---

## 5. Repo-by-Repo Status Summary

| Repo | Key Files | AGENTS.md Debian Track | wiki/Regression-matrix | tests/cli_test.rs |
|---|---|---|---|---|
| SigmaOS-changelog (top-level) | ✅ All | ✅ | ✅ | ✅ (8 tests) |
| SigmaOS-dd | ✅ All | ✅ | ✅ | — |
| SigmaOS-cksum | ✅ All | ✅ | ✅ | — |
| SigmaOS-split | ✅ All | ✅ | ✅ | — |
| SigmaOS-dircolors | ✅ All | ✅ | ✅ | — |
| SigmaOS-du | ✅ All | ✅ | ✅ | — |
| SigmaOS-env | ✅ All | ✅ | ✅ | — |
| SigmaOS-kill | ✅ All | ✅ | ✅ | — |
| SigmaOS-md5sum | ✅ All | ✅ | ✅ | — |
| SigmaOS-rm | ✅ All | ✅ | ✅ | — |
| SigmaOS-stat | ✅ All | ✅ | ✅ | — |
| SigmaOS-stty | ✅ All | ✅ | ✅ | — |
| SigmaOS-sum | ✅ All | ✅ | ✅ | — |
| SigmaOS-timeout | ✅ All | ✅ | ✅ | — |
| SigmaOS-touch | ✅ All | ✅ | ✅ | — |

---

## 6. Specific AI-Agent-Readiness Suggestions

1. **Add `tests/cli_test.rs` to all sub-repos** — Currently only the top-level repo has CLI integration tests. Each coreutils component should have tests for invalid flags, non-zero exit codes, and `--json` output.

2. **Add `cargo audit` to CI workflows** — The `sigmaos-engineering-principles-extended` skill recommends `cargo audit` in all CI. Currently only format/clippy/build/test are present.

3. **Pin GitHub Actions to full commit SHAs** — Already done for `actions/checkout`, `dtolnay/rust-toolchain`, `actions/cache`. Verify all workflows follow this.

4. **Add `CONTRIBUTING.md` and `SECURITY.md` to sub-repos** — Currently only present in top-level and SigmaOS-dd. All repos should have these.

5. **Create `.github/workflows/ci.yml` for sub-repos** — Currently only top-level and SigmaOS-dd/cksum/split have CI workflows. All sub-repos should have CI.

6. **Add `--dry-run` to destructive commands** — `rm`, and similar tools should support `--dry-run` per Debian-Mint parity skill.

---

## 7. Verification Gate (Before Any Commit)

Per `sigmaos-universal-component-maintenance` skill:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

When `[contract]` fields change, also run:
```sh
make verify  # in sigmaos-work/SigmaOS/
```

---

## 8. Conclusion

All 15 repos now have:
- Complete key file set (README.md, STATUS.md, AGENTS.md, COMPONENT.toml, tools-sigmaos.sh, wiki/Home.md)
- Debian/Mint track sections with stability gates
- Regression matrix wiki pages for Debian point-release tracking
- Component contracts with provides/depends_on and maturity

The remaining work is primarily operational: GPG key setup for signed `.deb` publishing, CI integration for regression testing, and GitHub Wiki sync to the `.wiki.git` remotes.
