#!/usr/bin/env bash
# SigmaOS interconnect hub — dpkg-buildflags component
exec "$(dirname "$0")/target/debug/sigmaos-dpkg-buildflags" "$@"
