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
# The build before the fixes, as a control in the timed runs.
if [[ "${LEG:-}" == *cold34* || "${LEG:-}" == *films* || "${LEG:-}" == *flash* || "${LEG:-}" == *old* ]]; then gh run download 51824022981 -R "$GITHUB_REPOSITORY" -n app-debug --dir "$out/../old"; fi
for a in $(find "$out" "$out/../old" -name 'rust-launcher-play-debug.apk' 2>/dev/null); do
  echo "$a: $("${bt}aapt2" dump xmltree --file AndroidManifest.xml "$a" | grep -iE 'resumeWhilePausing|networkSecurityConfig' | tr -s ' ' | tr '
' ' ')"
done | tee "$out/attributes.txt"
# Two bare home screens with Parem's window settings. The second also resumes
# while the previous app is still pausing, as Android's own launcher does.
cd ../home; mkdir "$work/home" "$work/homeres"
javac -nowarn --release 11 -cp "$jar" -d "$work/home" src/lab/home/Home.java
"${bt}aapt2" compile --dir res -o "$work/homeres"
for n in homea homeb; do
  d=$work/$n; mkdir "$d"; extra=; [ $n = homeb ] && extra='android:resumeWhilePausing="true"'
  "${bt}d8" --min-api 29 --lib "$jar" --output "$d" "$work/home/lab/home/Home.class"
  sed "s/PKG/$n/g; s/EXTRA/$extra/" AndroidManifest.xml > "$d/AndroidManifest.xml"
  "${bt}aapt2" link -I "$jar" --manifest "$d/AndroidManifest.xml" -o "$d/base.apk" "$work"/homeres/*.flat
  (cd "$d" && zip -q base.apk classes.dex)
  "${bt}zipalign" -f 4 "$d/base.apk" "$d/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/$n.apk" "$d/aligned.apk"
done
# Small stand-ins: a search app without an icon, an app named with three digits and a film player.
cd ../extra
for n in finder suomi video; do
  d=$work/$n; mkdir -p "$d/c"
  javac -nowarn --release 11 -cp "$jar" -d "$d/c" $n/src/*.java
  "${bt}d8" --min-api 29 --lib "$jar" --output "$d" $(find "$d/c" -name '*.class')
  "${bt}aapt2" link -I "$jar" --manifest $n/AndroidManifest.xml -o "$d/base.apk"
  (cd "$d" && zip -q base.apk classes.dex)
  "${bt}zipalign" -f 4 "$d/base.apk" "$d/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/$n.apk" "$d/aligned.apk"
done
# Touches with exact timing, and a reader for an app's packed network rules.
cd ../tools
for n in Inj Nsc; do
  mkdir -p "$work/$n"; javac -nowarn --release 11 -cp "$jar" -d "$work/$n" $n.java
  "${bt}d8" --min-api 29 --lib "$jar" --output "$work/$n" "$work/$n"/*.class; (cd "$work/$n" && zip -q "$out/${n,,}.jar" classes.dex)
done
ls "$out"
