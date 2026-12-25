#!/usr/bin/env bash
# Builds apk/lab-wall.apk with the test pictures inside.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
python3 ../pics.py "$work/assets"; ls -la "$work/assets"
"${bt}aapt2" compile --dir res -o "$work/res.zip"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -A "$work/assets" -o "$work/base.apk" "$work/res.zip"
mkdir "$work/classes"; javac -nowarn -Xlint:-options --release 8 -cp "$jar" -d "$work/classes" $(find src -name '*.java')
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-wall.apk" "$work/aligned.apk"
ls -la "$out/lab-wall.apk"
