#!/usr/bin/env bash
set -uo pipefail
# One argument keeps the legacy R8 smoke. An explicit APK is the signed
# :rust-launcher release for this matrix leg, with the same production ID.
if [[ $# -lt 1 || $# -gt 2 || ! ${1:-} =~ ^(play|full)$ ]]; then
  echo "Usage: $0 play|full [signed-rust.apk]" >&2
  exit 2
fi
launcher=kotlin
apk="app/build/outputs/apk/$1/release/app-$1-release.apk"
if [[ $# == 2 ]]; then
  launcher=rust
  apk=$2
fi
[[ -f $apk ]] || { echo "Missing $launcher release APK: $apk" >&2; exit 1; }
if [[ ${PAREM_INCIDENT_MONITORED:-} != 1 ]]; then exec bash scripts/ci-emulator-run.sh com.parem.launcher bash "$0" "$@"; fi
out=app/build/reports/minified-release
mkdir -p "$out"
# This Google emulator process is not needed for the test and can SIGILL on
# the hosted x86 emulator. Still fail on every crash after the test starts.
adb shell pm disable-user --user 0 com.google.android.googlequicksearchbox || exit 1
adb shell am force-stop com.google.android.googlequicksearchbox || exit 1
adb logcat -b main -b system -b crash -c
status=0
adb install -r "$apk" || status=1
adb install -r "release-smoke-driver/build/outputs/apk/debug/release-smoke-driver-debug.apk" || status=1
adb install -r "release-smoke-driver/build/outputs/apk/androidTest/debug/release-smoke-driver-debug-androidTest.apk" || status=1
if [ "$status" = 0 ]; then
  adb shell am instrument -w -e launcher "$launcher" -e class com.parem.smokedriver.ReleaseSmokeTest com.parem.smokedriver.test/androidx.test.runner.AndroidJUnitRunner >"$out/instrumentation.txt" 2>&1 || status=1
  for file in settings-row-failure.xml settings-row-failure.png; do
    adb pull "/sdcard/Android/data/com.parem.smokedriver/files/$file" "$out/$file" 2>/dev/null || true
  done
  cat "$out/instrumentation.txt"
  grep -Eq '^OK \(1 test\)' "$out/instrumentation.txt" || status=1
fi
adb logcat -d -v threadtime >"$out/logcat.txt" || status=1
if grep -E 'FATAL EXCEPTION|Fatal signal|FATAL EXCEPTION IN SYSTEM PROCESS' "$out/logcat.txt"; then
  echo 'Fatal exception or native crash in emulator logcat' >&2
  status=1
fi
exit "$status"
