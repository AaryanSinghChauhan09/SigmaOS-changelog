# SigmaOS-changelog

SigmaOS changelog management for rolling releases

## Overview

`SigmaOS-changelog` is a SigmaOS component repository. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## Debian Packaging Output

`SigmaOS-changelog` can render its rolling-release entries as a Debian
`debian/changelog` file for package builds:

```bash
sigmaos-changelog add 1.2.3-1
sigmaos-changelog item 1.2.3-1 added "Emit Debian changelog format"
sigmaos-changelog render-debian \
  --package sigmaos-changelog \
  --distribution UNRELEASED \
  --urgency medium \
  --maintainer "SigmaOS Maintainers <sigmaos@example.com>"
```

The renderer validates package names, Debian versions, distributions,
urgencies, and maintainer identity before emitting output accepted by
`dpkg-parsechangelog`.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
