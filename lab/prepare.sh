#!/usr/bin/env bash
# List the languages inside the finished build.
mkdir -p lab-out
tool=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1)aapt2
apk=$(find apk -name full.apk | head -1)
"$tool" version; "$tool" dump configurations "$apk" > lab-out/configurations.txt
"$tool" dump resources "$apk" | grep -A25 'string/not_now' | head -30 > lab-out/not-now.txt
exit 0
