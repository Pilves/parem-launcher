#!/usr/bin/env bash
# Fetches the build before the last fixes as apk/before.apk, for the picture comparison.
set -euo pipefail
case $LEG_JSON in *'"english"'*) ;; *) exit 0;; esac
work=$(mktemp -d); gh run download 51926831968 --repo "$GITHUB_REPOSITORY" -n app-debug --dir "$work"
cp "$(find "$work" -name rust-launcher-play-debug.apk | head -1)" apk/before.apk; ls -la apk
