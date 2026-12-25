#!/usr/bin/env bash
set -eu
jar=$(ls -d "$ANDROID_HOME"/platforms/android-3[4-6]/android.jar | sort -V | tail -1)
tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
mkdir -p /tmp/inj
javac --release 11 -cp "$jar" -d /tmp/inj lab/Inj.java
"$tools/d8" --min-api 29 --lib "$jar" --output apk/inj.jar /tmp/inj/*.class
ls -l apk/inj.jar
