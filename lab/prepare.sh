#!/usr/bin/env bash
# Builds apk/lab-wall.apk with the test pictures inside, apk/live.jar and apk/v713.apk.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
gh release download v7.1.3 --repo Pilves/parem-launcher --pattern '*.apk' --dir "$work/old"
"${bt}zipalign" -P 16 -f 4 "$(ls "$work"/old/*v7.1.3.apk)" "$work/a.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/v713.apk" "$work/a.apk"
"${bt}zipalign" -P 16 -f 4 "$(find "$out" -name full.apk | head -1)" "$work/b.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/new.apk" "$work/b.apk"
gh run download 51926831968 --repo Pilves/parem-launcher -n app-debug --dir "$work/before"
cp "$(find "$work/before" -name rust-launcher-play-debug.apk | head -1)" "$out/before.apk"
python3 ../pics.py "$work/assets"
# Real photos from the app's public daily list, cropped to the screen like the app does.
# setStream reads the content, not the name.
curl -sSf https://pilves.github.io/parem-launcher/wallpapers.json -o "$work/list.json"
photo() {
  url=$(jq -r --arg k "$2" --arg s "$3" '.[$k] | (if type == "string" then fromjson else . end) | .[$s] // empty' "$work/list.json"); url=${url%%\?*}
  [ -n "$url" ] && curl -sSfL --max-time 40 "$url?w=1080&h=2400&fit=crop&q=90&fm=jpg" -o "$work/assets/$1.png" || echo "no photo for $2"
}
photo leaves 0_0 light
# The pictures of the calculated sheets keep their own shape, as from a gallery.
whole() {
  url=$(jq -r --arg k "$2" --arg s "$3" '.[$k] | (if type == "string" then fromjson else . end) | .[$s] // empty' "$work/list.json"); url=${url%%\?*}
  [ -n "$url" ] && curl -sSfL --max-time 40 "$url?q=85&fm=jpg&fit=max&w=1600" -o "$work/assets/$1.png" || echo "no photo for $2"
}
whole snow 6_6 light; whole palm 3_3 dark; whole coast 5_17 dark; whole city 7_4 dark
n=0; for k in 3_26 1_3 2_14 1_4 1_21 2_3 1_28 0_4 0_9 1_24; do n=$((n + 1)); photo "l$(printf %02d $n)" $k light; done
n=0; for k in 1_12 11_2 3_27 9_3 5_12 8_23 4_16 1_5 4_30 3_11; do n=$((n + 1)); photo "d$(printf %02d $n)" $k dark; done
ls -la "$work/assets"
"${bt}aapt2" compile --dir res -o "$work/res.zip"
"${bt}aapt2" link -I "$jar" --manifest AndroidManifest.xml -A "$work/assets" -o "$work/base.apk" "$work/res.zip"
mkdir "$work/classes"; javac -nowarn -Xlint:-options --release 8 -cp "$jar" -d "$work/classes" $(find src -name '*.java')
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" $(find "$work/classes" -name '*.class')
(cd "$work" && zip -q base.apk classes.dex)
"${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
"${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-wall.apk" "$work/aligned.apk"
mkdir "$work/tool"; javac -nowarn --release 11 -cp "$jar" -d "$work/tool" ../tool/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$out/live.jar" "$work"/tool/*.class
ls -la "$out"/*
