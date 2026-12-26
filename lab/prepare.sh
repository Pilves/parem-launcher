#!/usr/bin/env bash
# Builds apk/inj.jar, taps with exact gaps for app_process.
set -euo pipefail
cd "$(dirname "$0")"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
w=$(mktemp -d); out=$(cd .. && pwd)/apk; javac -nowarn --release 11 -cp "$jar" -d "$w" Inj.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$out/inj.jar" "$w"/*.class; ls -l "$out/inj.jar"
# A plain list app to compare quick taps with.
cd ticks; work=$(mktemp -d); mkdir "$work/c"; keytool -genkeypair -keystore "$work/key.jks" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
javac -nowarn --release 11 -cp "$jar" -d "$work/c" Ticks.java; "${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/c" -name '*.class')
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -o "$work/base.apk"; (cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"; "${bt}apksigner" sign --ks "$work/key.jks" --ks-pass pass:android --out "$out/lab-ticks.apk" "$work/aligned.apk"
# The build before, to compare the places of texts with.
case "${LEG:-}" in *same*) cd "$out/.."; gh run download 51926831968 --repo "$GITHUB_REPOSITORY" --dir before; find before -name '*.apk';; esac
