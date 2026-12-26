#!/usr/bin/env bash
# Builds the helper: a silent keyboard, a screen reader for this script and an
# app that shows the intents it receives. Output: apk/lab-helper.apk.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1)
jar=$(ls "$ANDROID_HOME"/platforms/android-3[4-6]/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk; mkdir -p "$out" "$work/classes" "$work/res"
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
javac -nowarn --release 11 -cp "$jar" -d "$work/classes" src/com/lab/helper/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
"${bt}aapt2" compile --dir res -o "$work/res"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -o "$work/base.apk" "$work"/res/*.flat
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-helper.apk" "$work/aligned.apk"
ls -la "$out"/lab-helper.apk
# A widely used open-source calendar, to see how events arrive in another app.
if [[ "${LEG:-}" == *fossify* ]]; then
  gh release download 1.12.2 -R FossifyOrg/Calendar -p 'calendar-*-foss-release.apk' -O "$out/fossify-calendar.apk"
fi
# Another small launcher, to tell the system's behaviour from Parem's.
if [[ "${LEG:-}" == *cold* ]]; then gh release download v6.9.17 -R tanujnotes/Olauncher -p 'Olauncher-*.apk' -O "$out/olauncher.apk"; fi
