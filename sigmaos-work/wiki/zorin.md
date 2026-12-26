# SigmaOS – Zorin‑like Experience

> **Last Inspected:** 2026-12-26

## Kernel

- **Component**: `sigmaos-kernel-zorin`
- **Package manager**: `apt` (via `sigmaos‑apt`, Ubuntu/Zorin mirrors)
- **Installed package**: `linux-image-5.15` (generic)
- **Boot parameters**: `quiet splash vt.global_cursor=0` (applied by GRUB entry)

## Package Management

- **Wrapper**: `sigmaos‑apt`
- **Mirror generation**: creates `/etc/apt/sources.list.d/sigmaos.list` with Zorin/Ubuntu mirrors.
- **Typical command**: `sigmaos‑apt install firefox`

## Theming

- **Theme**: `sigmaos-theme-zorin`
- **Palette**: Zorin Grey (`#2A2A2A`, accent `#0078D7`)
- **Wallpaper**: `zorin‑default‑wallpaper.jpg`
- **Fonts**: `fonts‑crose‑untu`, `fonts‑font‑awesome`

## Init System

- **Default**: `systemd` (openrc optional)

## Snapshots & Rollback

- **Hook**: `90‑sigmaos‑snapshot.hook` in `/etc/apt/dpkg.d/`.
- **Commands**: `sigmaos‑snapshot create --description "pre‑apt upgrade"`.
- **Rollback**: `sigmaos‑rollback‑zorin`.

## Profile Management

- **Save**: `sigmaos‑profile‑save zorin‑stable`
- **Load**: `sigmaos‑profile‑load zorin‑stable`

## Maintenance & R&D (Debian-like stability)

- Track Ubuntu/Zorin stable releases and backport safe apt semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every apt flag vs. Ubuntu reference behavior.
- Regression watch: run apt differential tests on every Ubuntu point release in CI.

---

*See the SigmaOS wiki for component‑level docs.*
