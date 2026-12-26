#!/usr/bin/env bash
# Builds three small apps: apk/lab-{mark,plain,glass}.apk. Glass is translucent.
set -euo pipefail
cd "$(dirname "$0")/helper"
bt=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1); jar="$ANDROID_HOME/platforms/android-34/android.jar"
[ -f "$jar" ] || jar=$(ls "$ANDROID_HOME"/platforms/android-3*/android.jar | sort -V | tail -1)
work=$(mktemp -d); key=$work/key.jks; out=$(cd ../.. && pwd)/apk
keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias k -keyalg RSA -dname CN=lab -validity 1000 2>/dev/null
mkdir "$work/classes"; javac -nowarn -Xlint:-options --release 11 -cp "$jar" -d "$work/classes" src/lab/*.java
"${bt}d8" --min-api 29 --lib "$jar" --output "$work" "$work"/classes/lab/*.class
make() { # package, label, theme
  sed "s/lab.PKG/lab.$1/; s/LABEL/$2/; s/THEME/$3/" AndroidManifest.xml > "$work/AndroidManifest.xml"
  "${bt}aapt2" link -I "$jar" --manifest "$work/AndroidManifest.xml" -o "$work/base.apk"
  (cd "$work" && zip -q base.apk classes.dex)
  "${bt}zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
  "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/lab-$1.apk" "$work/aligned.apk"
}
make mark Aardvark Theme.Material.Light.NoActionBar
make plain Abacus Theme.Material.Light.NoActionBar
make glass Acetate Theme.Translucent.NoTitleBar
ls -la "$out"/lab-*.apk
# The last release and the new build under one throwaway key, to measure both.
gh release download v7.1.3 --repo "$GITHUB_REPOSITORY" --pattern '*.apk' --dir "$work/old"; cd "$out/.."
sign() { "${bt}zipalign" -P 16 -f 4 "$1" "$work/a.apk"; "${bt}apksigner" sign --ks "$key" --ks-pass pass:android --out "$out/$2" "$work/a.apk"; }
sign "$(ls "$work"/old/*v7.1.3.apk)" v713.apk
sign "$(find apk -name full.apk | head -1)" new.apk
