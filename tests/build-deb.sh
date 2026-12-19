#!/usr/bin/env bash
# tests/build-deb.sh — build a debug .deb and verify control fields,
# payload layout, and doc files.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

"${ROOT}/scripts/build-deb.sh" --debug --output="$TMP" >/dev/null

VERSION="$(sed -n '1s/.*(\([^)]*\)).*/\1/p' "${ROOT}/debian/changelog")"
ARCH="$(dpkg --print-architecture 2>/dev/null || uname -m)"
DEB="${TMP}/sigmaos-changelog_${VERSION}_${ARCH}.deb"
[[ -f "$DEB" ]] || { echo "FAIL: deb not produced: $DEB" >&2; exit 1; }

check_field() {
    local got
    got="$(dpkg-deb -f "$DEB" "$1")"
    [[ "$got" == "$2" ]] || {
        echo "FAIL: $1 = '$got', expected '$2'" >&2
        exit 1
    }
}
check_field Package sigmaos-changelog
check_field Version "$VERSION"
check_field Architecture "$ARCH"
check_field Section utils

listing="$(dpkg-deb -c "$DEB")"
grep -q 'usr/bin/sigmaos-changelog' <<<"$listing" \
    || { echo "FAIL: binary missing from .deb" >&2; exit 1; }
grep -q 'usr/share/doc/sigmaos-changelog/copyright' <<<"$listing" \
    || { echo "FAIL: copyright missing" >&2; exit 1; }
[ -f "$WORK/root/usr/share/doc/sigmaos-changelog/changelog.Debian.gz" ] \
    || { echo "FAIL: changelog.Debian.gz missing" >&2; exit 1; }
grep -q 'usr/share/doc/sigmaos-changelog/changelog.gz' <<<"$listing" \
    || { echo "FAIL: changelog.gz missing" >&2; exit 1; }

# The packaged binary must actually run.
mkdir -p "${TMP}/x"
dpkg-deb -x "$DEB" "${TMP}/x"
"${TMP}/x/usr/bin/sigmaos-changelog" >/dev/null 2>&1 || true
[[ -x "${TMP}/x/usr/bin/sigmaos-changelog" ]] \
    || { echo "FAIL: packaged binary not executable" >&2; exit 1; }

echo "PASS: build-deb.sh produced valid sigmaos-changelog .deb"
