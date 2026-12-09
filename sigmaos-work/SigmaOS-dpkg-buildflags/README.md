# SigmaOS-dpkg-buildflags

`dpkg-buildflags`-compatible build-flags query/export tool — a Rust port of
the dpkg 1.22.6 perl implementation including the vendor feature machinery
(Debian/Ubuntu/Devuan/Default), `Dpkg::Arch` tuple tables, buildflags.conf
parsing, and `DEB_*` environment overrides.

## Usage

```sh
sigmaos-dpkg-buildflags --dump                 # all flags KEY=value
sigmaos-dpkg-buildflags --get CFLAGS           # single flag
sigmaos-dpkg-buildflags --origin CFLAGS        # vendor|system|user|env
sigmaos-dpkg-buildflags --status               # full status report
sigmaos-dpkg-buildflags --query                # deb822 format
sigmaos-dpkg-buildflags --query-features hardening
sigmaos-dpkg-buildflags --list                 # supported flag names
sigmaos-dpkg-buildflags --export=sh|make|cmdline|configure
sigmaos-dpkg-buildflags --help / --version
```

## Fidelity

Byte-identical observable behaviour vs the reference tool: stdout/stderr
text, exit codes (including perl `die` `$!`/`$?` propagation quirks),
warning deduplication and line numbers, vendor detection via
`/etc/dpkg/origins`, `DPKG_ORIGINS_DIR`/`DPKG_DATADIR` overrides, and the
Ubuntu `debian/changelog` debug-prefix-map path.

## See Also

- `SigmaOS-dpkg` — package manager core
- `SigmaOS-dpkg-mergechangelogs` — changelog tooling
- `SigmaOS-deb-systemd-helper` / `SigmaOS-deb-systemd-invoke` — maintainer-script helpers
