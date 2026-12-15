#!/usr/bin/env bash
# Private half of run.sh. Run on the host. All device traffic goes through
# the explicitly chosen, offline Docker emulator. This is a destructive UI
# test for a disposable emulator, never a user's phone.
set -euo pipefail
umask 077
HERE=$(cd "$(dirname "$0")" && pwd)
ACTIVITY=com.parem.launcher.MainActivity
DOWNLOAD=/sdcard/Download/parem_settings.json
SAVED_DOWNLOAD=
SCENARIOS=()
while [ $# -gt 0 ]; do
    case "$1" in
        --serial) SERIAL=$2; shift 2 ;;
        --apk) APK=$2; shift 2 ;;
        --peer-apk) PEER_APK=$2; shift 2 ;;
        --jar) JAR=$2; shift 2 ;;
        --out) OUT=$2; shift 2 ;;
        -*) echo "unknown option $1" >&2; exit 2 ;;
        *) SCENARIOS+=("$1"); shift ;;
    esac
done
: "${SERIAL:?--serial}" "${APK:?--apk}" "${PEER_APK:?--peer-apk}" "${JAR:?--jar}" "${OUT:?--out}"
. "$HERE/scenarios.sh"
. "$HERE/safety.sh"
[ ${#SCENARIOS[@]} -gt 0 ] || SCENARIOS=("${ALL_SCENARIOS[@]}")
guard_args "${SCENARIOS[@]}" || exit 2
mkdir -- "$OUT"
WORK=$(mktemp -d "$OUT/.work.XXXXXXXX")
trap 'rm -rf -- "$WORK"' EXIT
# Validate and install these exact private copies, even if a build changes.
cp -- "$PEER_APK" "$WORK/peer.apk"
cp -- "$APK" "$WORK/app.apk"
PEER_APK=$WORK/peer.apk SELF_APK=$WORK/app.apk
inspect_apk "$PEER_APK" || exit 2
PEER_PKG=$PKG PEER_LABEL=$LABEL
inspect_apk "$SELF_APK" || exit 2
SELF_PKG=$PKG SELF_LABEL=$LABEL
. "$HERE/lib.sh"
guard_device || exit 2

# Device state this run changes, read once and put back on exit.
ORIGINAL_HOME=$(sh_ cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME | tail -1)
[[ $ORIGINAL_HOME =~ ^[a-zA-Z0-9._]+/[a-zA-Z0-9._]+$ ]] || exit 2
ORIGINAL_FONT=$(sh_ settings get system font_scale)
ORIGINAL_NIGHT=$(sh_ cmd uimode night | awk '{print $3}')
ORIGINAL_AUTOROTATE=$(sh_ settings get system accelerometer_rotation)
ORIGINAL_ROTATION=$(sh_ settings get system user_rotation)
ORIGINAL_ANIM=()
for s in window_animation_scale transition_animation_scale animator_duration_scale; do
    value=$(sh_ settings get global "$s")
    ORIGINAL_ANIM+=("$s=$value")
done

restore_setting() {
    if [ "$3" = null ]; then sh_ settings delete "$1" "$2" > /dev/null
    else sh_ settings put "$1" "$2" "$3"; fi
}

remove_test_data() {
    local failed=0
    remove_owned "$SELF_PKG" || failed=1
    remove_owned "$PEER_PKG" || failed=1
    remove_export || failed=1
    restore_density || failed=1
    return "$failed"
}

restore() {
    local status=$?
    set +e
    remove_test_data || status=2
    restore_download || status=2
    # Without a previous default, uninstalling the test Home clears its role.
    if [ "$ORIGINAL_HOME" != android/com.android.internal.app.ResolverActivity ]; then
        sh_ cmd package set-home-activity "$ORIGINAL_HOME" > /dev/null || status=2
    fi
    restore_setting system font_scale "$ORIGINAL_FONT" || status=2
    sh_ cmd uimode night "$ORIGINAL_NIGHT" > /dev/null || status=2
    restore_setting system accelerometer_rotation "$ORIGINAL_AUTOROTATE" || status=2
    restore_setting system user_rotation "$ORIGINAL_ROTATION" || status=2
    for a in "${ORIGINAL_ANIM[@]}"; do restore_setting global "${a%%=*}" "${a#*=}" || status=2; done
    sh_ rm -f "$DEVICE_JAR" || status=2
    sh_ rmdir "$DEVICE_WORK" || status=2
    if [ "$status" = 2 ]; then record_recovery; fi
    rm -rf -- "$WORK"
    exit "$status"
}

DEVICE_WORK=$(sh_ mktemp -d /data/local/tmp/parem-parity.XXXXXXXX)
[[ $DEVICE_WORK =~ ^/data/local/tmp/parem-parity\.[a-zA-Z0-9]{8}$ ]] || exit 2
DEVICE_JAR=$DEVICE_WORK/dump.jar
trap restore EXIT
trap 'exit 130' INT TERM
preserve_download || exit 2
A shell -T "cat > $DEVICE_JAR && chmod 400 $DEVICE_JAR" < "$JAR"

# Fixed device state for both apps: no animations, portrait, normal font, light.
for s in window_animation_scale transition_animation_scale animator_duration_scale; do sh_ settings put global "$s" 0; done
sh_ settings put system accelerometer_rotation 0
sh_ settings put system user_rotation 0
sh_ settings put system font_scale 1.0
sh_ cmd uimode night no > /dev/null
DENSITY=$(sh_ wm density | awk '/Physical|Override/ {d = $3} END {print d}')
[[ $DENSITY =~ ^[0-9]+$ ]] || exit 2
{
    echo "pkg=$PKG"
    echo "label=$LABEL"
    echo "apk_sha256=$(sha256sum < "$SELF_APK" | cut -c1-64)"
    echo "sdk=$(sh_ getprop ro.build.version.sdk)"
    echo "abi=$(sh_ getprop ro.product.cpu.abi)"
    echo "size=$(screen_size)"
    echo "density=$DENSITY"
} > "$OUT/device.txt"

status=0
for name in "${SCENARIOS[@]}"; do
    echo "$PKG: scenario $name" >&2
    SCENARIO_DIR="$OUT/$name"
    mkdir -- "$SCENARIO_DIR"
    : > "$WORK/noise.txt"
    PKG=$SELF_PKG APK=$SELF_APK LABEL=$SELF_LABEL
    # set -e is ignored in a condition, so the subshell runs on its own line.
    set +e
    ( set -e; "scenario_$name" )
    result=$?
    set -e
    if [ "$result" = 0 ]; then
        echo ok > "$SCENARIO_DIR/result.txt"
    else
        last=$(cat "$SCENARIO_DIR/.last" 2> /dev/null || echo none)
        PKG=$SELF_PKG step "failed" > /dev/null 2>&1 || true
        echo "failed after step $last" > "$SCENARIO_DIR/result.txt"
        status=1
    fi
    sort -u "$WORK/noise.txt" > "$SCENARIO_DIR/noise.txt"
    remove_test_data || exit 2
done
exit "$status"
