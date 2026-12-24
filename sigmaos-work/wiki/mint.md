# SigmaOS – Mint-Class Experience (LMDE-style)

SigmaOS has no separate Mint-branded image; the Mint-class desktop
experience is delivered by the **Debian Edition** (`debian.md`) — an
LMDE-style derivative: Debian trixie base + a signed `trixie-sigmaos`
overlay — plus a fleet of `mint*` compatibility components that port
the Mint desktop conventions onto the SigmaOS stack.

## Distribution Model

- **Base**: Debian `trixie` (stable), pinned to a dated
  `snapshot.debian.org` archive for reproducible builds — the same
  model LMDE uses (Debian base + derivative overlay repo).
- **Overlay**: `SigmaOS-pkgs-deb` reprepro suite `trixie-sigmaos`
  (+ `trixie-sigmaos-security`), published to GitHub Pages until
  `pkgs.sigmaos.org` exists; signing pending maintainer key custody.
- **No forked Debian packages**: the overlay ships SigmaOS meta
  packages and tools only — same non-goal as LMDE's approach of
  staying close to Debian archives.

## Mint-Parity Components

| Mint convention | SigmaOS component | Status |
|---|---|---|
| `apt`/`mint`-sources friendly update UX | `SigmaOS-apt-mint` — APT security-pocket/policy integration | Implemented (Rust) |
| `mintlocale` language support tool | `SigmaOS-mintlocale` — locale.list parser/generator | Implemented (Rust) |
| `mintwelcome` first-run welcome | `SigmaOS-welcome` (+ `mintwelcome`-class first-boot flow in ISO) | Implemented; packaged as `.deb` |
| `mintstick` USB writer | `SigmaOS-mintstick` | Component present |
| `mintdrives`/`mintinstall`-class driver & software UX | `SigmaOS-mint-drivers` | Component present |
| `timeshift`-style snapshots (Mint default) | `SigmaOS-timeshift` + `80sigmaos-timeshift-snapshot` apt hook on the Debian image | Implemented; live on trixie image |
| Compatibility dispatch layer | `SigmaOS-mint` — backend-dispatch CLI over apt/dpkg | Implemented (Rust, tested) |
| Update/backup managers | `SigmaOS-mintnanny`-class components, `SigmaOS-update`, `SigmaOS-backup-manager` | Component present |
| Update policy engine (channel + per-class auto/hold decisions) | `SigmaOS-mintupdate` — `UpdateBackend` trait, stable/current channels, CLI | Implemented locally (Beta); GitHub repo pending |
| Software sources management (`sources.list`/deb822) | `SigmaOS-mintsources` — `.sources` + `.list` parse/validate/add/remove | Implemented locally (Beta); GitHub repo pending |
| Backup snapshots with integrity manifests | `SigmaOS-mintbackup` — create/verify/restore/prune, SHA-256 manifests | Implemented locally (Beta); GitHub repo pending |
| Security-only unattended upgrades | `SigmaOS-unattended-upgrades` — origin-pattern matcher + upgrade planner | Beta; wired into `trixie-sigmaos-security` overlay |

## Desktop & Session

- **Session**: XFCE on X11 — deliberately the "comfort" edition vs.
  the Arch track's Hyprland/Wayland flagship; documented as an
  intentional split, not a gap.
- **Theme**: `sigmaos-theme-debian` (Debian Blue palette).
- **Apps OOTB**: Firefox ESR, LibreOffice-class office components,
  VLC/GStreamer, CUPS printing, Bluetooth (`bluez`+`blueman`),
  Orca + AT-SPI2 accessibility.
- **Audio**: PipeWire + WirePlumber + `pipewire-pulse` compat —
  matches current Mint/LMDE direction.

## Installer & Updates

- **Installer**: Debian Installer preseed path — unattended install
  verified in QEMU on BIOS **and** UEFI (`debian-installer-e2e.yml`,
  matrix run `51264858658` green).
- **Updates**: `unattended-upgrades` + `needrestart` +
  `apt-listchanges` configured on the image; `trixie`,
  `trixie-updates`, `trixie-security`, `trixie-sigmaos`, and
  `trixie-sigmaos-security` sources shipped.
- **Point-release cadence**: SigmaOS Debian point releases track
  Debian `13.x` within ~2 weeks (plan §4.5); upgrade-path e2e is the
  remaining open gate.

## Honest Gaps vs. Mint/LMDE

- Signed overlay + signed ISO pending maintainer GPG key custody.
- No Calcastah-style GUI installer yet — d-i preseed is
  automation-friendly but less polished than the Mint installer UX.
- No dedicated Mint-branded ISO; "Mint-class" is a compatibility and
  UX-parity claim, not a rebrand.
- arm64 image not yet built (amd64 only, declared).

---
*Verified state lives in `SigmaOS-ISO/STATUS.md`,
`SigmaOS-pkgs-deb/STATUS.md`, and `~/SIGMAOS_DEBIAN_GAP_PLAN.md`.*
