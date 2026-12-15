#!/usr/bin/env bash
# Capture every parity scenario for one app on one emulator. Runs where adb
# reaches the device (the emulator container); compare.mjs reads the output.
#
#   capture.sh --serial emulator-5554 --apk app.apk --pkg com.parem.launcher.perfref \
#       --label "Parem Debug" --out DIR [--peer-apk B.apk --peer-pkg PKG --peer-label L] \
#       [--activity com.parem.launcher.MainActivity] [scenario ...]
#
# The peer app is only installed by the transfer scenario, which exports from
# one app and imports into the other. The device is left as found: the apps
# are uninstalled and the Home app, rotation, font scale, dark mode and
# animation scales are restored.
set -uo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ACTIVITY=com.parem.launcher.MainActivity
PEER_APK="" PEER_PKG="" PEER_LABEL=""
SCENARIOS=()
while [ $# -gt 0 ]; do
    case "$1" in
        --serial) SERIAL=$2; shift 2 ;;
        --apk) APK=$2; shift 2 ;;
        --pkg) PKG=$2; shift 2 ;;
        --label) LABEL=$2; shift 2 ;;
        --out) OUT=$2; shift 2 ;;
        --activity) ACTIVITY=$2; shift 2 ;;
        --peer-apk) PEER_APK=$2; shift 2 ;;
        --peer-pkg) PEER_PKG=$2; shift 2 ;;
        --peer-label) PEER_LABEL=$2; shift 2 ;;
        -*) echo "unknown option $1" >&2; exit 2 ;;
        *) SCENARIOS+=("$1"); shift ;;
    esac
done
: "${SERIAL:?--serial}" "${APK:?--apk}" "${PKG:?--pkg}" "${LABEL:?--label}" "${OUT:?--out}"
SELF_PKG=$PKG SELF_APK=$APK SELF_LABEL=$LABEL
mkdir -p "$OUT"
WORK=$(mktemp -d "$OUT/.work.XXXX")
export SERIAL PKG WORK
# shellcheck source=lib.sh
. "$HERE/lib.sh"
# shellcheck source=scenarios.sh
. "$HERE/scenarios.sh"
[ ${#SCENARIOS[@]} -gt 0 ] || SCENARIOS=("${ALL_SCENARIOS[@]}")

# Device state this run changes, read once and put back on exit.
ORIGINAL_HOME=$(sh_ cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME | tail -1)
ORIGINAL_FONT=$(sh_ settings get system font_scale)
ORIGINAL_NIGHT=$(sh_ cmd uimode night | awk '{print $3}')
ORIGINAL_AUTOROTATE=$(sh_ settings get system accelerometer_rotation)
ORIGINAL_ROTATION=$(sh_ settings get system user_rotation)
ORIGINAL_ANIM=()
for s in window_animation_scale transition_animation_scale animator_duration_scale; do
    ORIGINAL_ANIM+=("$s=$(sh_ settings get global "$s")")
done
# Export writes Download/parem_settings.json; one already there would make
# the app write "parem_settings (1).json" instead.
SAVED_DOWNLOAD=/data/local/tmp/parity-saved-parem_settings.json
sh_ "[ -f /sdcard/Download/parem_settings.json ] && mv /sdcard/Download/parem_settings.json $SAVED_DOWNLOAD"

restore() {
    for p in "$SELF_PKG" ${PEER_PKG:+"$PEER_PKG"}; do sh_ pm uninstall "$p" > /dev/null 2>&1; done
    sh_ rm -f /sdcard/Download/parem_settings.json
    sh_ "[ -f $SAVED_DOWNLOAD ] && mv $SAVED_DOWNLOAD /sdcard/Download/parem_settings.json"
    sh_ cmd package set-home-activity "$ORIGINAL_HOME" > /dev/null
    if [ "$ORIGINAL_FONT" = null ]; then sh_ settings delete system font_scale > /dev/null; else sh_ settings put system font_scale "$ORIGINAL_FONT"; fi
    sh_ cmd uimode night "$ORIGINAL_NIGHT" > /dev/null
    sh_ settings put system accelerometer_rotation "$ORIGINAL_AUTOROTATE"
    sh_ settings put system user_rotation "$ORIGINAL_ROTATION"
    for a in "${ORIGINAL_ANIM[@]}"; do sh_ settings put global "${a%%=*}" "${a#*=}"; done
    sh_ rm -f "$DEVICE_XML" /data/local/tmp/parity-a11y.jar
    rm -rf "$WORK"
}
trap restore EXIT

# Fixed device state for both apps: no animations, portrait, normal font, light.
for s in window_animation_scale transition_animation_scale animator_duration_scale; do sh_ settings put global "$s" 0; done
sh_ settings put system accelerometer_rotation 0
sh_ settings put system user_rotation 0
sh_ settings put system font_scale 1.0
sh_ cmd uimode night no > /dev/null
A push "$HERE/a11y-dump.jar" /data/local/tmp/parity-a11y.jar > /dev/null || exit 1

{
    echo "pkg=$PKG"
    echo "label=$LABEL"
    echo "apk_md5=$(md5sum < "$APK" | cut -c1-32)"
    echo "sdk=$(sh_ getprop ro.build.version.sdk)"
    echo "abi=$(sh_ getprop ro.product.cpu.abi)"
    echo "size=$(screen_size)"
    echo "density=$(sh_ wm density | awk '/Physical/ {print $3}')"
} > "$OUT/device.txt"

status=0
for name in "${SCENARIOS[@]}"; do
    if ! declare -F "scenario_$name" > /dev/null; then echo "unknown scenario $name" >&2; status=2; continue; fi
    echo "scenario $name" >&2
    SCENARIO_DIR="$OUT/$name"
    rm -rf "$SCENARIO_DIR"
    mkdir -p "$SCENARIO_DIR"
    STEP=0
    : > "$WORK/noise.txt"
    PKG=$SELF_PKG APK=$SELF_APK LABEL=$SELF_LABEL
    # set -e is ignored in a condition, so the subshell runs on its own line.
    ( set -e; "scenario_$name" )
    if [ $? = 0 ]; then
        echo ok > "$SCENARIO_DIR/result.txt"
    else
        # A failed step is itself a parity result: compare.mjs reports where
        # each app stopped. Keep the screen that stopped it.
        PKG=$SELF_PKG step "failed" > /dev/null 2>&1 || true
        echo "failed after step $(cat "$SCENARIO_DIR/.last" 2> /dev/null)" > "$SCENARIO_DIR/result.txt"
        status=1
    fi
    sort -u "$WORK/noise.txt" > "$SCENARIO_DIR/noise.txt"
done
exit $status
