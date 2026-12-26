#!/usr/bin/env bash
# Builds apk/net.jar, a small https check that runs with app_process.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
w=$(mktemp -d); javac -nowarn --release 11 -cp "$jar" -d "$w" Net.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$w" "$w"/*.class
out=$(cd ../.. && pwd)/apk; (cd "$w" && zip -q "$out/net.jar" classes.dex); ls -l "$out/net.jar"
