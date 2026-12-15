#!/usr/bin/env bash
# Install v6.3.1 and its Rust replacement on an empty Android 14 emulator.
# Both debug APKs need the same signing key. Leave the default Home alone.
set -euo pipefail
[[ $# == 4 && $1 == --disposable-emulator && $2 =~ ^emulator-[0-9]+$ ]] || {
    echo "Usage: $0 --disposable-emulator SERIAL v6.3.1.apk rust.apk" >&2
    exit 2
}
serial=$2
old=$3
new=$4
ACTIVITY=com.parem.launcher.MainActivity
package=com.parem.launcher.debug
# Reuse the comparison harness's package, install and cleanup guards.
source "$(dirname "$0")/../../rust-launcher/tests/parity/safety.sh"
A() { timeout 90s adb -s "$serial" "$@"; }
sh_() { A shell "$@" | tr -d '\r'; }
[[ $(A get-serialno) == "$serial" && $(sh_ getprop ro.kernel.qemu) == 1 &&
   $(sh_ getprop ro.build.version.sdk) == 34 && $(sh_ am get-current-user) == 0 &&
   $(sh_ pm list users | grep -c 'UserInfo{') == 1 ]] || { echo "Need a single-user API 34 emulator" >&2; exit 1; }
for apk in "$old" "$new"; do
    inspect_apk "$apk"
    [[ $PKG == "$package" ]] || exit 1
done
WORK=$(mktemp -d)
cleanup() {
    remove_owned "$package" || exit 1
    rmdir "$WORK"
}
trap cleanup EXIT

start() {
    local launch
    launch=$(sh_ am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n "$package/$ACTIVITY")
    grep -q '^Status: ok' <<< "$launch"
}
wait_for_jobs() {
    local jobs
    for _ in {1..30}; do
        jobs=$(sh_ dumpsys jobscheduler | awk -v pkg="$package/" '$1 == "JOB" && index($0, pkg)')
        if [[ $1 == old ]]; then
            [[ $jobs == *"androidx.work.systemjobscheduler:"*"SystemJobService"* ]] && return 0
        elif [[ $jobs == *"/2:"*".rust.Jobs"* && $jobs != *"SystemJobService"* ]]; then
            return 0
        fi
        sleep 1
    done
    echo "Unexpected jobs for $1 build: $jobs" >&2
    return 1
}

install_owned "$old" "$package"
# Simulate a settings import. This must enqueue real WorkManager work on
# the first run, including a namespace the default scheduler cannot see.
A shell -T "run-as $package sh -c 'mkdir -p shared_prefs && cat > shared_prefs/com.parem.launcher.xml'" <<'XML'
<map>
    <boolean name="FIRST_OPEN" value="false" />
    <int name="ONBOARDING_VERSION_SEEN" value="3" />
    <string name="APP_NAME_1">Upgrade test</string>
    <string name="APP_PACKAGE_1">com.android.settings</string>
    <string name="APP_ACTIVITY_CLASS_NAME_1">com.android.settings.Settings</string>
    <string name="APP_USER_1">UserHandle{0}</string>
    <int name="THEME_SCHEDULE_MODE" value="2" />
    <boolean name="SCHEDULED_JOBS_STALE" value="true" />
</map>
XML
start
wait_for_jobs old
uid=$(sh_ pm list packages -U "$package")
[[ $uid == "package:$package uid:"* ]]
echo "Found the v6.3.1 theme job"

digest=$(sha256sum < "$new" | cut -d' ' -f1)
[[ $(A shell -T pm install -r -t -S "$(stat -c %s "$new")" < "$new") == Success ]]
path=$(installed_path "$package")
[[ $(sh_ sha256sum "$path" | cut -d' ' -f1) == "$digest" ]]
printf '%s %s\n' "$digest" "$path" > "$WORK/owned-$package"
[[ $(sh_ pm list packages -U "$package") == "$uid" ]]
start
wait_for_jobs new
prefs=$(sh_ run-as "$package" cat shared_prefs/com.parem.launcher.xml)
grep -Fq 'name="THEME_SCHEDULE_MODE" value="2"' <<< "$prefs"
grep -Fq 'name="APP_NAME_1">Upgrade test</string>' <<< "$prefs"
sh_ run-as "$package" test ! -f no_backup/androidx.work.workdb
echo "Rust kept the UID, Home slot and schedule, and retired the legacy job"
