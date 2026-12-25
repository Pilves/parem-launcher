#!/usr/bin/env bash
# Builds apk/lab-wall.apk with the test pictures inside.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
python3 ../pics.py "$work/assets"
# A dozen real photos from the app's public daily list. setStream reads the content, not the name.
curl -sSf https://pilves.github.io/parem-launcher/wallpapers.json -o "$work/list.json"
n=0
for pick in 0_0:light 0_1:light 0_2:light 3_10:light 5_5:light 7_15:light 9_1:light 12_25:light 0_1:dark 4_4:dark 6_21:dark 10_10:dark; do
  n=$((n + 1)); url=$(jq -r --arg k "${pick%:*}" --arg s "${pick#*:}" '.[$k][$s] // empty' "$work/list.json" | sed 's/w=2000&q=99/w=1600\&q=85/')
  [ -n "$url" ] && curl -sSfL --max-time 40 "$url" -o "$work/assets/photo$(printf %02d $n).png" || echo "no photo for $pick"
done
ls -la "$work/assets"
"${bt}aapt2" compile --dir res -o "$work/res.zip"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -A "$work/assets" -o "$work/base.apk" "$work/res.zip"
mkdir "$work/classes"; javac -nowarn -Xlint:-options --release 8 -cp "$jar" -d "$work/classes" $(find src -name '*.java')
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-wall.apk" "$work/aligned.apk"
ls -la "$out/lab-wall.apk"
