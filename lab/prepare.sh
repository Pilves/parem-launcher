#!/usr/bin/env bash
# Builds three small apps: apk/lab-{target,plain,late}.apk. Only target opens web links.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
"${bt}aapt2" compile --dir res -o "$work/res.zip"
for n in target plain late one two three four secret; do
  d=$work/$n; mkdir -p "$d/java" "$d/classes"
  sed "s/lab.PKG/lab.$n/; s/LABEL/Lab ${n^}/g" AndroidManifest.xml > "$d/AndroidManifest.xml"
  [ $n = target ] || sed -i '/<!-- browser -->/,/<!-- end -->/d' "$d/AndroidManifest.xml"
  "${bt}aapt2" link -I "$jar" --custom-package lab --manifest "$d/AndroidManifest.xml" --java "$d/java" -o "$d/base.apk" "$work/res.zip"
  javac -nowarn -Xlint:-options --release 8 -cp "$jar" -d "$d/classes" $(find src "$d/java" -name '*.java')
  "${bt}d8" --min-api 29 --lib "$jar" --output "$d" $(find "$d/classes" -name '*.class')
  (cd "$d" && zip -q base.apk classes.dex)
  "${bt}zipalign" -f 4 "$d/base.apk" "$d/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-$n.apk" "$d/aligned.apk"
done
ls -la "$out"/lab-*.apk
mkdir "$work/prof"; javac -nowarn --release 11 -cp "$jar" -d "$work/prof" ../prof/lab/Prof.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" "$work"/prof/lab/*.class; (cd "$work" && zip -q "$out/prof.jar" classes.dex)
# The build before, to compare the first question about locking.
case "${LEG:-}" in lock*) gh run download 51926831968 --repo "$GITHUB_REPOSITORY" --dir "$out/../before"; find "$out/../before" -name '*.apk';; esac
