#!/usr/bin/env bash
# On disposable CI images with ARM translation, exercise the actual ARM64
# library as well as the emulator's default x86_64 one. Run after performance
# measurements so the install cannot affect the timings.
set -euo pipefail
[[ ${PAREM_INCIDENT_MONITORED:-} == 1 ]] || { echo 'Expected the CI emulator wrapper' >&2; exit 1; }
abis=$(adb shell getprop ro.product.cpu.abilist | tr -d '\r')
if [[ ,$abis, != *,arm64-v8a,* ]]; then
    echo "ARM64 unavailable on this emulator ($abis)"
    exit 0
fi

pkg=com.parem.launcher.debug
dir=app/build/outputs/apk
adb install --no-incremental -r -t --abi arm64-v8a "$dir/play/debug/app-play-debug.apk"
adb install --no-incremental -r -t "$dir/androidTest/play/debug/app-play-debug-androidTest.apk"
adb shell dumpsys package "$pkg" | grep 'primaryCpuAbi=arm64-v8a'
report=app/build/smoke-diagnostics/arm64.txt
adb shell am instrument -w -e class com.parem.launcher.NativeCoreTest \
    "$pkg.test/androidx.test.runner.AndroidJUnitRunner" | tee "$report"
# am instrument exits zero on an assertion failure or an empty test selection.
grep -Eq '^OK \([1-9][0-9]* tests?\)' "$report"
