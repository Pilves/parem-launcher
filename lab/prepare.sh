#!/usr/bin/env bash
# Builds apk/inj.jar, taps with exact gaps for app_process.
set -euo pipefail
cd "$(dirname "$0")"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
w=$(mktemp -d); out=$(cd .. && pwd)/apk; javac -nowarn --release 11 -cp "$jar" -d "$w" Inj.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$out/inj.jar" "$w"/*.class; ls -l "$out/inj.jar"
