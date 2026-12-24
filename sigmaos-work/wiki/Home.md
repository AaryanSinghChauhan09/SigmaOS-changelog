# SigmaOS Fleet Wiki

SigmaOS is a rolling-release, multi-distribution operating system with over **1,949 components** spanning a full Linux system stack — kernel, userland, desktop environments, development tools, games, media, networking, and more.

## Distribution Guides

SigmaOS ships as multiple distribution personalities, each with its own kernel, package manager, theming, and rollback tooling:

| Distribution | Package Manager | Theme Palette | Guide |
|---|---|---|---|
| Arch-like | `pacman` via `sigmaos-pacman` | Arch Green `#179A3F` | [arch.md](arch.md) |
| Debian-like | `apt` via `sigmaos-apt` | Debian Blue `#1F2351` | [debian.md](debian.md) |
| Fedora-like | `dnf` via `sigmaos-dnf` | Fedora Blue-Orange | [fedora.md](fedora.md) |
| Gentoo-like | `emerge` via `sigmaos-emerge` | Gentoo Blue-Yellow | [gentoo.md](gentoo.md) |
| Zorin-like | `apt` via `sigmaos-apt` | Zorin Grey `#2A2A2A` | [zorin.md](zorin.md) |
| Mint-class (LMDE-style) | `apt` via `sigmaos-apt` + `sigmaos-mint` dispatch | Debian Blue `#1F2351` | [mint.md](mint.md) |

## Fleet Overview

| Metric | Count |
|---|---|
| Total components | 1,949 |
| Implemented | 1,134+ |
| Stable | 24 |
| Beta | 959 |

## Component Categories

Components are organized by tier (0–5) and category:

- **Tier 0–1** — Core kernel, init, bootloader, and low-level system primitives
- **Tier 2** — Userland libraries, language runtimes, and system services
- **Tier 3** — Desktop environment, compositor, shell, and window management
- **Tier 4** — Applications, tools, games, and productivity software
- **Tier 5** — Experimental, niche, and research components

**Category breakdown** (top categories): `sigmaos` (371), `system` (29), `data-science` (20), `craft` (20), `tools` (19), `packaging` (13), `security` (11), `gui-platform` (11)

## Cross-Cutting Engineering Rules

All SigmaOS components follow these fleet-wide rules:

- **License:** GPL-3.0-or-later
- **Safety:** `#![forbid(unsafe_code)]` in all Rust crates
- **Testing:** AAA + FIRST (Fast, Isolated, Repeatable, Self-Validating, Timely)
- **Identity:** SigmaOS identity only — no upstream project references in shipped code or UI
- **Secrets:** No hardcoded secrets; use environment variables or the SigmaOS secret manager
- **Branches:** Single `main` branch; feature branches only for tested work
- **Verification gate:** `cargo fmt --check` → `cargo clippy -D warnings` → `cargo build` → `cargo test`

## Common Operations

```sh
# Build a component
cargo build

# Run tests
cargo test

# Lint
cargo clippy -- -D warnings

# Format check
cargo fmt --check

# Profile management
sigmaos-profile-save <name>
sigmaos-profile-load <name>

# Snapshots
sigmaos-snapshot create --description "pre-upgrade"
```

## Component Registry

Each component has a `COMPONENT.toml` manifest (name, tier, provides, depends_on, maturity) and a `wiki/` directory. The fleet registry lives at [AaryanSinghChauhan09/SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS).

---

*Each component's `wiki/` directory contains a `Home.md` overview and a `<name>_Wiki.md` page with metadata, engineering principles, and development guidance.*
