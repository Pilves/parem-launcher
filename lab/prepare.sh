#!/usr/bin/env bash
# Builds 250 launchable apps without code and one app with two test widgets into stubs/.
set -euo pipefail
cd "$(dirname "$0")"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
out=$(cd .. && pwd)/stubs; mkdir -p "$out"; work=$(mktemp -d); key=$work/key.jks
export bt jar
keytool -genkeypair -keystore "$key" -storetype PKCS12 -storepass android -keypass android -alias lab -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
python3 stubs.py "$work/src"
mkdir -p "$work/raw" "$work/aligned"
one() {
  n=$(basename "$1"); "${bt}aapt2" compile --dir "$1/res" -o "$1/res.zip"
  "${bt}aapt2" link -I "$jar" --manifest "$1/AndroidManifest.xml" -o "$2/raw/$n.apk" "$1/res.zip"
}
export -f one
ls -d "$work"/src/s* | xargs -P 8 -I{} bash -c 'one {} '"$work"
mkdir -p "$work/w/java" "$work/w/classes"
"${bt}aapt2" compile --dir widget/res -o "$work/w/res.zip"
"${bt}aapt2" link -I "$jar" --manifest widget/AndroidManifest.xml --java "$work/w/java" -o "$work/raw/widget.apk" "$work/w/res.zip"
javac -nowarn --release 11 -cp "$jar" -d "$work/w/classes" $(find widget -name '*.java') $(find "$work/w/java" -name '*.java')
"${bt}d8" --min-api 29 --lib "$jar" --output "$work/w" $(find "$work/w/classes" -name '*.class')
(cd "$work/w" && zip -q "$work/raw/widget.apk" classes.dex)
ls "$work/raw" | xargs -P 8 -I{} "${bt}zipalign" -f 4 "$work/raw/{}" "$work/aligned/{}"
java -cp "${bt}lib/apksigner.jar" Sign.java "$key" "$work/aligned" "$out"
ls "$out" | wc -l
