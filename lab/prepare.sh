#!/usr/bin/env bash
# Puts apk/v631.apk, apk/v713.apk and apk/new.apk (one throwaway key) and apk/notes.apk beside the builds.
set -euo pipefail
cd "$(dirname "$0")/.."; out=$PWD/apk
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1)
jar=$(ls "$ANDROID_HOME"/platforms/android-3[0-9]/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
gh release download v6.3.1 --repo Pilves/parem-launcher --pattern '*.apk' --dir "$work/old"
gh release download v7.1.3 --repo Pilves/parem-launcher --pattern '*.apk' --dir "$work/old"
sign() {
  "${bt}zipalign" -P 16 -f 4 "$1" "$work/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/$2" "$work/aligned.apk"
  "${bt}aapt2" dump badging "$out/$2" | head -1
}
sign "$(ls "$work"/old/*v6.3.1.apk)" v631.apk
sign "$(ls "$work"/old/*v7.1.3.apk)" v713.apk
sign "$(find apk -name full.apk | head -1)" new.apk
cd lab/helper; mkdir -p "$work/java" "$work/classes"
"${bt}aapt2" compile --dir res -o "$work/res.zip"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml --java "$work/java" -o "$work/base.apk" "$work/res.zip"
javac -nowarn --release 11 -cp "$jar" -d "$work/classes" $(find src "$work/java" -name '*.java')
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/notes.apk" "$work/aligned.apk"
ls -la "$out"/*.apk
