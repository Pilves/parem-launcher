#!/usr/bin/env bash
set -eu
jar=$(ls -d "$ANDROID_HOME"/platforms/android-3[4-6]/android.jar | sort -V | tail -1)
tools=$(ls -d "$ANDROID_HOME"/build-tools/3[4-6]* | sort -V | tail -1)
mkdir -p /tmp/inj /tmp/ctl/dex
javac --release 11 -cp "$jar" -d /tmp/inj lab/Inj.java
"$tools/d8" --min-api 29 --lib "$jar" --output apk/inj.jar /tmp/inj/*.class
javac --release 11 -cp "$jar" -d /tmp/ctl lab/ctl/Home.java
"$tools/d8" --min-api 29 --lib "$jar" --output /tmp/ctl/dex /tmp/ctl/lab/home/*.class
"$tools/aapt2" link -I "$jar" --manifest lab/ctl/AndroidManifest.xml -o /tmp/ctl/a.apk
(cd /tmp/ctl/dex && zip -q ../a.apk classes.dex)
"$tools/zipalign" -f 4 /tmp/ctl/a.apk /tmp/ctl/b.apk
keytool -genkeypair -keystore /tmp/ctl/k -storepass android -alias a -keyalg RSA -dname CN=lab -validity 30 2>/dev/null
"$tools/apksigner" sign --ks /tmp/ctl/k --ks-pass pass:android --out apk/ctl.apk /tmp/ctl/b.apk
ls -l apk/inj.jar apk/ctl.apk
mkdir -p /tmp/loc; javac --release 11 -cp "$jar" -d /tmp/loc lab/loc/Loc.java
"$tools/d8" --min-api 29 --lib "$jar" --output apk/loc.jar /tmp/loc/*.class
gh release download v7.1.3 --repo Pilves/parem-launcher --pattern '*.apk' --dir /tmp/old
sign() { "$tools/zipalign" -P 16 -f 4 "$1" /tmp/a.apk; "$tools/apksigner" sign --ks /tmp/ctl/k --ks-pass pass:android --out "apk/$2" /tmp/a.apk; }
sign "$(ls /tmp/old/*v7.1.3.apk)" v713.apk; sign "$(find apk -name full.apk | head -1)" new.apk
