#!/usr/bin/env bash
# Builds apk/net.jar (https check), apk/inj.jar (timed touches), apk/loc.jar (phone languages) and apk/lab-a11y.apk (node reader and keyboard).
set -euo pipefail
cd "$(dirname "$0")"; here=$(pwd); out=$(cd .. && pwd)/apk
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
for f in helper/Net.java Inj.java Loc.java; do
  w=$(mktemp -d); n=$(basename "$f" .java); javac -nowarn --release 11 -cp "$jar" -d "$w" "$f"
  "${bt}d8" --min-api 29 --lib "$jar" --output "$w" "$w"/*.class; (cd "$w" && zip -q "$out/${n,,}.jar" classes.dex)
done
cd a11y; work=$(mktemp -d); key=$work/key.jks; mkdir "$work/classes" "$work/res"
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
javac -nowarn --release 11 -cp "$jar" -d "$work/classes" src/lab/a11y/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
"${bt}aapt2" compile --dir res -o "$work/res"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -o "$work/base.apk" "$work"/res/*.flat
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-a11y.apk" "$work/aligned.apk"
ls -la "$out"/*.jar "$out"/lab-a11y.apk
# The build before the fixes, to compare with.
case "${LEG:-}" in *old*) cd "$out"; rm -rf $(find . -name rust-launcher-play-debug.apk); gh run download 51824022981 --repo "$GITHUB_REPOSITORY" --dir "$out/before"; find . -name 'rust-launcher-play-debug.apk';; esac
