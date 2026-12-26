#!/usr/bin/env bash
# Builds two small apps with test widgets: apk/lab-one.apk and apk/lab-two.apk.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
"${bt}aapt2" compile --dir res -o "$work/res.zip"
for n in one two; do
  d=$work/$n; mkdir -p "$d/java" "$d/classes"
  cp AndroidManifest.xml "$d/AndroidManifest.xml"; extra=()
  if [ $n = two ]; then
    sed -i 's/package="lab.widgets"/package="lab.second"/; s/@string\/app/Lab second/g; s/"Size box"/"Removable box"/; s/"Long list"/"Removable rows"/; s/"Needs setup"/"Removable form"/; s/"Tap counter"/"Removable taps"/; s/"Broken layout"/"Removable bad"/' "$d/AndroidManifest.xml"
    extra=(--custom-package lab.widgets)
  fi
  "${bt}aapt2" link -I "$jar" --manifest "$d/AndroidManifest.xml" --java "$d/java" "${extra[@]}" -o "$d/base.apk" "$work/res.zip"
  javac -nowarn -Xlint:-options --release 8 -cp "$jar" -d "$d/classes" $(find src "$d/java" -name '*.java')
  "${bt}d8" --min-api 29 --lib "$jar" --output "$d" $(find "$d/classes" -name '*.class')
  (cd "$d" && zip -q base.apk classes.dex)
  "${bt}zipalign" -f 4 "$d/base.apk" "$d/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-$n.apk" "$d/aligned.apk"
done
ls -la "$out"/lab-*.apk
# The upgrade part also needs the old release and the new one under one key.
case $LEG_JSON in *'"upgrade"'*)
  gh release download v7.1.3 --repo "$GITHUB_REPOSITORY" --pattern '*.apk' --dir "$work/old"
  for p in "$(ls "$work"/old/*v7.1.3.apk):v713.apk" "$(find "$out" -name full.apk | head -1):new.apk"; do
    "${bt}zipalign" -P 16 -f 4 "${p%:*}" "$work/aligned.apk"
    "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/${p##*:}" "$work/aligned.apk"
    "${bt}aapt2" dump badging "$out/${p##*:}" | head -1
  done;;
esac
