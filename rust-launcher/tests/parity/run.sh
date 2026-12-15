#!/usr/bin/env bash
# Capture both debug apps in one disposable, network-isolated Docker emulator.
# Run on a Linux host with Node 22, JAVA_HOME, ANDROID_HOME and Docker.
#
#   PARITY_DISPOSABLE=1 SERIAL=emulator-5554 ./run.sh CONTAINER OUT_DIR A.apk B.apk [scenario ...]
#
# The owner-only emulator must be unlocked, English, with neither package
# installed (including retained data). Capture temporarily changes Home,
# animation scales, font, rotation and night mode. The rotation test also
# temporarily overrides handset density for tablet coverage. The wellbeing scenario
# grants usage access to the disposable test app, removed with that install.
# OUT_DIR stays on the host. Each run creates a private directory beneath it.
# Settings export scenarios refuse existing Download/parem_settings.json. Set
# PARITY_PRESERVE_DOWNLOAD_SHA256 to its exact digest to temporarily move that
# file to a unique sibling. Restoration verifies the hash and never overwrites.
set -euo pipefail
[ $# -ge 4 ] || { sed -n '2,11p' "$0" >&2; exit 2; }
export PARITY_CONTAINER=$1
out=$2 apk_a=$3 apk_b=$4
shift 4
here=$(cd "$(dirname "$0")" && pwd)
: "${ANDROID_HOME:?ANDROID_HOME}" "${JAVA_HOME:?JAVA_HOME}" "${SERIAL:?explicit SERIAL required}"
tools=$ANDROID_HOME/build-tools/36.0.0
platform=$ANDROID_HOME/platforms/android-36/android.jar
[ "${PARITY_DISPOSABLE:-}" = 1 ] || { echo "Expected PARITY_DISPOSABLE=1" >&2; exit 2; }
umask 077
mkdir -p -- "$out"
work=$(mktemp -d "$out/parity.XXXXXXXX")
echo "Parity evidence: $work" >&2
mkdir "$work/classes" "$work/harness"
# Keep the actions identical across both sides of a long capture.
cp -r "$here"/{capture.sh,safety.sh,lib.sh,scenarios.sh,prefs,compare.mjs,allow-list.json} "$work/harness"
"$JAVA_HOME/bin/javac" -source 8 -target 8 -Xlint:-options -nowarn -cp "$platform" \
    -d "$work/classes" "$here/A11yDump.java"
PATH=$JAVA_HOME/bin:$PATH "$tools/d8" --min-api 29 --lib "$platform" \
    --output "$work/a11y-dump.jar" "$work/classes/A11yDump.class"
status=0
# Capture failures are results too. Compare where both apps stopped.
capture() {
    local side=$1 apk=$2 peer=$3
    shift 3
    bash "$work/harness/capture.sh" --serial "$SERIAL" --apk "$apk" --peer-apk "$peer" \
        --jar "$work/a11y-dump.jar" --out "$work/$side" "$@" || status=$?
    [ "$status" -le 1 ] && [ -f "$work/$side/device.txt" ] || exit 2
}
capture a "$apk_a" "$apk_b" "$@"
capture b "$apk_b" "$apk_a" "$@"
node "$work/harness/compare.mjs" "$work/a" "$work/b" --allow "$work/harness/allow-list.json" || exit 1
exit "$status"
