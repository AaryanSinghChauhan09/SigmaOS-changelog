# SigmaOS – Arch‑like Experience

> **Last Inspected:** 2026-12-26

## Kernel

- **Component**: `sigmaos-kernel-arch`
- **Package manager**: `pacman` (via `sigmaos‑pacman`)
- **Installed package**: `linux` (from `[core]`)
- **Boot parameters**: default Arch parameters (applied by systemd‑boot/GRUB)

## Package Management

- **Wrapper**: `sigmaos‑pacman`
- **Mirror generation**: writes `/etc/pacman.d/sigmaos.conf` with core/extra servers.
- **Typical command**: `sigmaos‑pacman install base-devel`

## Theming

- **Theme**: `sigmaos-theme-arch`
- **Palette**: Arch Green (`#179A3F`)
- **Wallpaper**: `arch‑base‑wallpaper.png` (included)
- **Fonts**: `fonts‑crose‑untu`, `fonts‑font‑awesome`

## Init System

- **Default**: `systemd` (switchable to `openrc`)
- **Services**: `sigmaos‑init‑systemd` / `sigmaos‑init‑openrc`

## Snapshots & Rollback

- **Hook**: `90‑sigmaos‑snapshot.hook` placed in `/etc/pacman.d/`.
- **Commands**: `sigmaos‑snapshot create --description "pre‑pacman upgrade"` etc.
- **Rollback**: `sigmaos‑rollback‑arch` restores previous generation.

## Profile Management

- **Save**: `sigmaos‑profile‑save arch‑rolling`
- **Load**: `sigmaos‑profile‑load arch‑rolling`

## Maintenance & R&D (Debian-like stability)

- Track Arch Linux stable releases and backport safe pacman semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every pacman flag vs. Arch reference behavior.
- Regression watch: run pacman differential tests on every Arch point release in CI.

---

*Refer to the SigmaOS wiki for component‑specific details.*
