# SigmaOS – Fedora‑like Experience

> **Last Inspected:** 2026-12-26

## Kernel

- **Component**: `sigmaos-kernel-fedora`
- **Package manager**: `dnf` (via `sigmaos‑dnf`)
- **Installed package**: `kernel` (from Fedora `[core]`)
- **Boot parameters**: default Fedora kernel cmdline

## Package Management

- **Wrapper**: `sigmaos‑dnf`
- **Mirror generation**: writes `/etc/yum.repos.d/fedora-sigmaos.repo` etc.
- **Typical command**: `sigmaos‑dnf install firefox`

## Theming

- **Theme**: `sigmaos-theme-fedora`
- **Palette**: Fedora Blue‑Orange (`#1D2351`, `#cc5777`)
- **Wallpaper**: `fedora‑default‑wallpaper.jpg`
- **Fonts**: `fonts‑crose‑untu`, `fonts‑font‑awesome`

## Init System

- **Default**: `systemd` (openrc optional)

## Snapshots & Rollback

- **Hook**: `90‑sigmaos‑snapshot.hook` in `/etc/dnf/plugins/` (or equivalent).
- **Commands**: `sigmaos‑snapshot create --description "pre‑dnf upgrade"`.
- **Rollback**: `sigmaos‑rollback‑fedora`.

## Profile Management

- **Save**: `sigmaos‑profile‑save fedora‑stable`
- **Load**: `sigmaos‑profile‑load fedora‑stable`

## Maintenance & R&D (Debian-like stability)

- Track Fedora stable releases and backport safe dnf semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every dnf flag vs. Fedora reference behavior.
- Regression watch: run dnf differential tests on every Fedora point release in CI.

---

*More information in the SigmaOS wiki.*
