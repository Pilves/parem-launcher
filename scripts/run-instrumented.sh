#!/usr/bin/env bash
if [[ ${PAREM_INCIDENT_MONITORED:-} != 1 ]]; then exec bash scripts/ci-emulator-run.sh com.parem.launcher.debug bash "$0" "$@"; fi
# Disposable CI emulator only. With a run count, repeats the drawer tests in
# fresh processes to measure a failure rate; without one, runs the Play suite
# and, unless the fourth argument is false, the Full suite.
set -uo pipefail

runs=${1:-0}
single_device=${3:-true}
full=${4:-true}
pkg=com.parem.launcher.debug
tests=(swipeUpOpensDrawer omniboxLaunchesApp)
diag_out=app/build/smoke-diagnostics
mkdir -p "$diag_out"
adb logcat -v threadtime >"$diag_out/continuous-logcat.txt" 2>&1 &
logcat_pid=$!

capture_failure() {
  local label=$1
  timeout --kill-after=2s 8s adb logcat -d -v threadtime >"$diag_out/$label-logcat.txt" 2>&1 || true
  # DropBoxManagerService ANDs search arguments, so query tags separately.
  for tag in data_app_crash data_app_anr data_app_native_crash system_app_crash; do
    timeout --kill-after=2s 8s adb shell dumpsys dropbox --print "$tag" >"$diag_out/$label-dropbox-$tag.txt" 2>&1 || true
  done
  timeout --kill-after=2s 8s adb shell ls -la /data/tombstones >"$diag_out/$label-tombstones.txt" 2>&1 || true
}

finish() {
  local result=$?
  if [ "$result" -ne 0 ]; then capture_failure exit; fi
  kill "$logcat_pid" 2>/dev/null || true
  wait "$logcat_pid" 2>/dev/null || true
}
trap finish EXIT

collect_diagnostics() {
  mkdir -p "$diag_out"
  timeout --kill-after=2s 8s adb pull /data/local/tmp/parem-diag/. "$diag_out" >/dev/null 2>&1 || true
}

if [ "${runs:-0}" -le 0 ]; then
  status=0
  filter=()
  if [[ $single_device == false ]]; then
    filter=(-Pandroid.testInstrumentationRunnerArguments.notAnnotation=com.parem.launcher.SingleDevice)
  elif [[ $single_device != true ]]; then
    echo "Invalid single-device profile selection: $single_device" >&2
    exit 1
  fi
  if [[ $full != true && $full != false ]]; then
    echo "Invalid Full flavour selection: $full" >&2
    exit 1
  fi
  if [[ $full == false && ${2:-false} == true ]]; then
    echo 'The performance comparison installs the Full APK, so it needs the Full suite.' >&2
    exit 1
  fi
  if ! timeout --kill-after=10s 5m bash scripts/test-inventory/discover.sh Play; then
    echo 'Play discovery inventory failed' >&2
    exit 1
  fi
  if timeout --kill-after=10s 30m ./gradlew connectedPlayDebugAndroidTest "${filter[@]}"; then
    :
  else
    play_result=$?
    status=1
    capture_failure play
    cp -r app/build/reports/androidTests/connected "$diag_out/play-failure-report" 2>/dev/null || true
    cp -r app/build/outputs/androidTest-results/connected "$diag_out/play-failure-results" 2>/dev/null || true
    if [ "$(timeout --kill-after=2s 8s adb get-state 2>/dev/null)" != device ]; then
      echo 'Emulator unavailable after Play tests; skipping remaining phases and failing.' >&2
      collect_diagnostics
      exit 1
    fi
    if [ "$play_result" -eq 124 ] || [ "$play_result" -eq 137 ]; then
      # The Gradle client can time out while device instrumentation is still running.
      echo 'Play timed out; skipping Full and performance to avoid overlapping instrumentation.' >&2
      collect_diagnostics
      exit 1
    fi
  fi
  if [[ $full == true ]] && ! timeout --kill-after=10s 5m bash scripts/test-inventory/discover.sh Full; then
    echo 'Full discovery inventory failed' >&2
    exit 1
  fi
  if [[ $full == true ]] && ! timeout --kill-after=10s 30m ./gradlew connectedFullDebugAndroidTest "${filter[@]}"; then
    status=1
    capture_failure full
    if [ "$(timeout --kill-after=2s 8s adb get-state 2>/dev/null)" != device ]; then
      echo 'Emulator unavailable after Full tests; skipping performance and failing.' >&2
      collect_diagnostics
      exit 1
    fi
  fi
  if [ "${2:-false}" = true ]; then
    if ! timeout --kill-after=10s 22m bash scripts/perf-compare.sh; then
      status=1
      capture_failure perf
    fi
  fi
  if [ "$status" -eq 0 ] && ! timeout --kill-after=5s 2m bash scripts/check-rust-emulator.sh; then
    status=1
    capture_failure arm64
  fi
  collect_diagnostics
  exit "$status"
fi

timeout --kill-after=10s 15m ./gradlew installPlayDebug installPlayDebugAndroidTest || exit 1
mkdir -p "$diag_out"
failed=0
for ((i = 1; i <= runs; i++)); do
  test=${tests[$((i % ${#tests[@]}))]}
  if ! timeout --kill-after=2s 8s adb shell pm clear "$pkg" >/dev/null; then
    echo "stress $i $test FAIL: package clear failed" >&2
    failed=$((failed + 1))
    break
  fi
  output=$(timeout --kill-after=10s 15m adb shell am instrument -w -e class "com.parem.launcher.SmokeTest#$test" \
    "$pkg.test/androidx.test.runner.AndroidJUnitRunner" 2>&1)
  result=$?
  if [ "$result" -eq 0 ] && grep -q 'OK (1 test)' <<<"$output"; then
    echo "stress $i $test pass"
  else
    failed=$((failed + 1))
    echo "stress $i $test FAIL"
    printf '%s\n' "$output" >"$diag_out/run-$i-$test.txt"
    grep -m1 -E 'AssertionError|Exception|INSTRUMENTATION_' <<<"$output" | cut -c1-200 || true
    if [ "$(timeout --kill-after=2s 8s adb get-state 2>/dev/null)" != device ]; then
      echo 'Emulator unavailable; stopping stress run and failing.' >&2
      break
    fi
  fi
done
collect_diagnostics
echo "DRAWER_STRESS failed=$failed of=$runs"
[ "$failed" -eq 0 ]
