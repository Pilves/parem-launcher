#!/usr/bin/env bash
# Build an isolated launchable app solely for the disposable-emulator quiet fixture.
set -euo pipefail
sdk=${ANDROID_SDK_ROOT:-${ANDROID_HOME:?Android SDK is required}}
tools="$sdk/build-tools/36.0.0"
platform="$sdk/platforms/android-36/android.jar"
src=scripts/quiet-fixture
out=app/build/quiet-fixture
mkdir -p "$out/classes" "$out/dex"
"$tools/aapt2" link -o "$out/unsigned.apk" -I "$platform" --manifest "$src/AndroidManifest.xml"
javac -source 8 -target 8 -bootclasspath "$platform" -d "$out/classes" "$src"/src/com/parem/quietfixture/*.java
"$tools/d8" --lib "$platform" --min-api 29 --output "$out/dex" "$out"/classes/com/parem/quietfixture/*.class
(cd "$out/dex" && zip -q ../unsigned.apk classes.dex)
"$tools/zipalign" -f 4 "$out/unsigned.apk" "$out/aligned.apk"
keytool -genkeypair -keystore "$out/fixture.keystore" -storepass android -keypass android -alias fixture \
    -dname 'CN=Parem CI quiet fixture' -keyalg RSA -validity 2 -noprompt >/dev/null 2>&1
"$tools/apksigner" sign --ks "$out/fixture.keystore" --ks-key-alias fixture --ks-pass pass:android --key-pass pass:android \
    --out "$out/quiet-fixture.apk" "$out/aligned.apk"
