#!/usr/bin/env bash
if [[ ${PAREM_INCIDENT_MONITORED:-} != 1 ]]; then exec bash scripts/ci-emulator-run.sh com.parem.launcher.debug bash "$0" "$@"; fi
# Run only on a fresh disposable CI emulator: the fixtures opt in to listener access,
# and the positive one installs a synthetic launchable app that posts notifications.
# Full still runs after a Play failure; each failing flavour keeps its own logcat.
set -uo pipefail
[[ ${GITHUB_ACTIONS:-} == true ]] || { echo 'CI only' >&2; exit 1; }
[[ $(adb shell getprop ro.kernel.qemu | tr -d '\r') == 1 ]] || { echo 'Emulator required' >&2; exit 1; }
fixture=com.parem.quietfixture
if adb shell pm path "$fixture" | grep -q '^package:'; then
    echo 'Refusing to replace an existing fixture package' >&2
    exit 1
fi
mkdir -p app/build
trap 'adb logcat -d -v threadtime > app/build/quiet-fixture-logcat.txt || true; adb uninstall "$fixture" >/dev/null 2>&1 || true' EXIT
status=0
for flavor in Play Full; do
    # Installed per flavour: uninstalling drops anything the previous flavour left snoozed
    if ! adb install app/build/quiet-fixture/quiet-fixture.apk ||
        ! adb shell pm grant "$fixture" android.permission.POST_NOTIFICATIONS; then
        echo "Could not install the fixture app for $flavor" >&2
        exit 1
    fi
    timeout --kill-after=10s 12m ./gradlew "connected${flavor}DebugAndroidTest" \
        -Pandroid.testInstrumentationRunnerArguments.class=com.parem.launcher.QuietNotificationFixtureTest,com.parem.launcher.QuietPositiveFixtureTest \
        -Pandroid.testInstrumentationRunnerArguments.quiet_fixture=true \
        -Pandroid.testInstrumentationRunnerArguments.quiet_positive_fixture=true
    result=$?
    # A fixture that skips (its opt-in argument lost) would leave this run green while testing nothing
    xml=$(find app/build/outputs/androidTest-results/connected -path "*/${flavor,,}/*" -name 'TEST-*.xml' -exec cat {} + 2>/dev/null)
    if [ "$result" -eq 0 ] && { [[ $xml != *'<testcase'* ]] || [[ $xml == *'<skipped'* ]]; }; then
        echo "$flavor skipped a quiet fixture or reported no results" >&2
        result=1
    fi
    if [ "$result" -ne 0 ]; then
        status=1
        adb logcat -d -v threadtime > "app/build/quiet-fixture-${flavor,,}-failure-logcat.txt" 2>&1 || true
        if [ "$result" -eq 124 ] || [ "$result" -eq 137 ]; then
            # The Gradle client can time out while instrumentation still runs; never overlap it
            echo "$flavor timed out; skipping the remaining flavour" >&2
            break
        fi
    fi
    adb uninstall "$fixture" >/dev/null 2>&1 || true
done
exit "$status"
