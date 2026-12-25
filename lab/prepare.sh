#!/usr/bin/env bash
# Builds apk/bank.apk, an app that later goes missing.
set -euo pipefail
cd "$(dirname "$0")/.."; out=$PWD/apk
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1)
jar=$(ls "$ANDROID_HOME"/platforms/android-3[0-9]/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
cd lab/helper; mkdir -p "$work/java" "$work/classes"
"${bt}aapt2" compile --dir res -o "$work/res.zip"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml --java "$work/java" -o "$work/base.apk" "$work/res.zip"
javac -nowarn --release 11 -cp "$jar" -d "$work/classes" $(find src "$work/java" -name '*.java')
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/bank.apk" "$work/aligned.apk"
ls -la "$out"/*.apk
