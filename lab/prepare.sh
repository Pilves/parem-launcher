#!/usr/bin/env bash
# Builds apk/lab-a11y.apk: a node reader, a stand-in screen reader and a silent voice that logs speech.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk; mkdir "$work/classes" "$work/res"
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
javac -nowarn --release 11 -cp "$jar" -d "$work/classes" src/lab/a11y/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
"${bt}aapt2" compile --dir res -o "$work/res"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -o "$work/base.apk" "$work"/res/*.flat
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-a11y.apk" "$work/aligned.apk"
ls -la "$out/lab-a11y.apk"
# Taps and keys with exact gaps, run by app_process.
mkdir "$work/inj"; javac -nowarn --release 11 -cp "$jar" -d "$work/inj" ../Inj.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$out/inj.jar" "$work"/inj/*.class
# A public build of the open source TalkBack, for images without one.
case "${LEG:-}" in *tb*)
  curl -sSfL --max-time 120 https://raw.githubusercontent.com/GrapheneOS/platform_external_talkback/17-qpr2/prebuilt/TalkBack.apk -o "$out/talkback.apk"
  "${bt}aapt2" dump badging "$out/talkback.apk" | grep -E "^package|dkVersion|native-code";;
esac
