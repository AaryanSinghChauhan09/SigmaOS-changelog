# SigmaOS – Gentoo‑like Experience

> **Last Inspected:** 2026-12-26

## Kernel

- **Component**: `sigmaos-kernel-gentoo`
- **Package manager**: `emerge` (via `sigmaos‑emerge`)
- **Installed package**: `sys-kernel/gentoo-sources` (or `linux` meta‑package)
- **Boot parameters**: set via `/etc/boot.conf` or GRUB; typical `quiet splash`

## Package Management

- **Wrapper**: `sigmaos‑emerge`
- **Use flags**: respected through `/etc/portage/make.conf`
- **Typical command**: `sigmaos‑emerge sys-kernel/gentoo-sources`

## Theming

- **Theme**: `sigmaos-theme-gentoo`
- **Palette**: Gentoo Blue‑Yellow (`#003366`, `#fcc419`)
- **Wallpaper**: `gentoo‑default‑wallpaper.jpg`
- **Fonts**: `fonts‑crose‑untu`, `fonts‑font‑awesome`

## Init System

- **Default**: `openrc` (systemd also available)
- **Services**: provided by `sigmaos‑init‑openrc` and `sigmaos‑init‑systemd`

## Snapshots & Rollback

- **Hook**: `90‑sigmaos‑snapshot.hook` placed in `/etc/portage/hooks/` (or appropriate directory).
- **Commands**: `sigmaos‑snapshot create --description "pre‑emerge upgrade"`.
- **Rollback**: `sigmaos‑rollback‑gentoo` (restores previous generation).

## Profile Management

- **Save**: `sigmaos‑profile‑save gentoo‑rolling`
- **Load**: `sigmaos‑profile‑load gentoo‑rolling`

## Maintenance & R&D (Debian-like stability)

- Track Gentoo stable releases and backport safe portage semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every emerge flag vs. Gentoo reference behavior.
- Regression watch: run portage differential tests on every Gentoo point release in CI.

---

*For further details, consult the SigmaOS component docs.*
