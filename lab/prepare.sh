#!/usr/bin/env bash
# Builds apk/lab-duo.apk (an app with two screens), and signs the last release and the new build with one key.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
sign() { "${bt}zipalign" -P 16 -f 4 "$1" "$work/a.apk"; "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/$2" "$work/a.apk"; }
mkdir "$work/classes"; javac -nowarn -Xlint:-options --release 11 -cp "$jar" -d "$work/classes" src/lab/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" "$work"/classes/lab/*.class
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -o "$work/base.apk"; (cd "$work" && zip -q base.apk classes.dex); sign "$work/base.apk" lab-duo.apk
gh release download v7.1.3 --repo "$GITHUB_REPOSITORY" --pattern '*.apk' --dir "$work/old"; cd "$out/.."
sign "$(ls "$work"/old/*v7.1.3.apk)" v713.apk
sign "$(find apk -name full.apk | head -1)" new.apk
ls -la "$out"/*.apk
