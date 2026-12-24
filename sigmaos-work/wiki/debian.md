# SigmaOS – Debian Edition (trixie)

The Debian track is the most mature SigmaOS distribution path: a
reproducible Debian trixie live ISO with an unattended installer,
verified on both BIOS and UEFI firmware in CI.

## Image & Installer

- **Live ISO**: built by `SigmaOS-ISO/scripts/build_debian_live.sh`
  inside `debian:trixie-slim` via live-build; snapshot-pinned and
  byte-for-byte reproducible (`SOURCE_DATE_EPOCH` = HEAD commit time;
  verified identical SHA-256 across double builds, CI run `51010218156`).
- **Firmware**: BIOS (isolinux) + UEFI (GRUB EFI via OVMF) — both
  covered by `debian-installer-e2e.yml`.
- **Installer**: Debian Installer with a credential-free shipped
  `preseed.cfg`; CI appends a throwaway password only in the test
  harness. Unattended install → Phase B filesystem checks → Phase C
  installed-system serial login, all green (BIOS run `50845221369`,
  UEFI run `51259805934`).
- **Disk layout**: LVM + ext4 root, separate `/boot`; GRUB installs in
  BIOS or UEFI mode to match the boot medium.

## Package Management

- **Backend**: `apt`/`dpkg` on trixie; SigmaOS wrappers `sigmaos-apt`,
  `sigmaos-dpkg`, `sigmaos-pm` (dispatcher) track installs in the
  SigmaOS solver DB.
- **Overlay repo**: `SigmaOS-pkgs-deb` publishes the `trixie-sigmaos`
  reprepro suite — currently live (unsigned dev publish) on GitHub
  Pages at `https://aaryansinghchauhan09.github.io/SigmaOS-pkgs-deb/`.
  Once maintainer GPG secrets are configured, publishes are signed and
  the ISO ships `sigmaos-archive-keyring.gpg` +
  `sigmaos-debian-trixie.sources` so `apt install sigmaos-*` works
  out of the box.
- **Suite contents**: `sigmaos-base`, `sigmaos-desktop-xfce`,
  `sigmaos-changelog`, `sigmaos-doctor`, `sigmaos-welcome`,
  `sigmaos-live-credentials`, plus the Mint-parity tools
  `sigmaos-mintupdate`, `sigmaos-mintsources`, `sigmaos-mintbackup`,
  `sigmaos-mintstick` (all in `sigmaos-base`'s `Depends`).
- **QA tooling**: `SigmaOS-piuparts` (install/purge rootfs diff with
  content hashing), `SigmaOS-autopkgtest` (DEP-8 parser + `--execute`
  runner), `SigmaOS-sbuild` (clean-room chroot build planner),
  `SigmaOS-ufw` (nftables policy compiler with persistent config) —
  all Beta with AAA tests.
- **Install verification**: `tests/repo-install.sh` in
  `SigmaOS-pkgs-deb` builds every deb, assembles a flat apt repo, and
  runs a real `apt-get install sigmaos-base` inside a pinned
  `debian:trixie-slim` container against the live trixie archive —
  dependency resolution, payload install, and per-binary smoke all
  verified end-to-end before the signed overlay publish.

## Init System

- **Default**: `systemd` (Debian trixie default; `systemd-sysv` compat).
- **Alternative supervisors**: `SigmaOS-init-openrc`,
  `SigmaOS-init-runit`, `SigmaOS-init` components provide non-systemd
  unit/script paths for derivatives that drop systemd.

## Theming & Desktop

- **Theme**: `sigmaos-theme-debian` — Debian Blue palette.
- **Session**: XFCE live session on the ISO; Hyprland remains the
  Arch-track default.

## Snapshots & Rollback

- **Components**: `SigmaOS-snapshot`, `SigmaOS-snapshot-manager`,
  `SigmaOS-rollback` provide snapshot/rollback primitives.
- **Debian-track note**: LVM/ext4 layout means block-level snapshots
  are not yet wired into the Debian install path — see
  `SigmaOS-ISO/STATUS.md` readiness item 6 (upgrade path) for the
  current gap list.

## Component Map

| Area | Components |
|---|---|
| Kernel/userland | `SigmaOS-kernel-debian`, `SigmaOS-linux-debian` |
| Packages | `SigmaOS-apt*`, `SigmaOS-dpkg*`, `SigmaOS-pkgs-deb`, `SigmaOS-mmdebstrap`, `SigmaOS-debootstrap` |
| Boot | `SigmaOS-grub`, `SigmaOS-efi-boot`, `SigmaOS-secure-boot` |
| Init | `SigmaOS-init-systemd`, `SigmaOS-init-openrc`, `SigmaOS-init-runit` |
| ISO/installer | `SigmaOS-ISO` (`iso/debian-live/`), d-i preseed |
| QA/release | `SigmaOS-piuparts`, `SigmaOS-autopkgtest`, `SigmaOS-sbuild`, `SigmaOS-lintian`-class gates in `SigmaOS-pkgs-deb` CI |
| Firewall | `SigmaOS-ufw`, `SigmaOS-firewall-manager` |
| Theming | `SigmaOS-theme-debian` |

---
*Verified state lives in `SigmaOS-ISO/STATUS.md` and
`SigmaOS-pkgs-deb/STATUS.md`; the fleet gap plan is
`~/SIGMAOS_DEBIAN_GAP_PLAN.md`.*
