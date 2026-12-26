#!/usr/bin/env bash
# Builds four small apps that post notifications on request: apk/lab-{chat,mail,news,shop}.apk.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
mkdir "$work/classes"; javac -nowarn --release 11 -cp "$jar" -d "$work/classes" src/lab/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" "$work"/classes/lab/*.class
for n in chat mail news shop; do
  sed "s/lab.PKG/lab.$n/; s/LABEL/Lab ${n^}/" AndroidManifest.xml > "$work/AndroidManifest.xml"
  "${bt}aapt2" link -I "$jar" --manifest "$work/AndroidManifest.xml" -o "$work/base.apk"
  (cd "$work" && zip -q base.apk classes.dex)
  "${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-$n.apk" "$work/aligned.apk"
done
ls -la "$out"/lab-*.apk
# The published 7.1.3 and the release-like new build, signed alike so that one updates the other.
if [[ "${LEG:-}" == *update* ]]; then
  cd ../..; gh release download v7.1.3 --repo Pilves/parem-launcher --pattern '*.apk' --dir "$work/old"
  sign() { "${bt}zipalign" -P 16 -f 4 "$1" "$work/a.apk"; "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/$2" "$work/a.apk"; "${bt}aapt2" dump badging "$out/$2" | head -1; }
  sign "$(ls "$work"/old/*v7.1.3.apk)" v713.apk; sign "$(find apk -name full.apk | head -1)" new.apk
fi
