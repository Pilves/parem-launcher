#!/usr/bin/env bash
# Capture both apps on one emulator, then compare them on the host.
#
#   run.sh CONTAINER SHARED_DIR A.apk B.apk [scenario ...]
#
# CONTAINER runs the emulator and adb (no network, no node); SHARED_DIR is a
# folder mounted at the same path inside it. Capture runs there; compare.mjs
# runs here, with Node 22. Package names and labels are read from the APKs.
# Environment: ANDROID_HOME (aapt2, d8, android.jar), JAVA_HOME (javac),
# SERIAL (default emulator-5554).
set -euo pipefail
[ $# -ge 4 ] || { sed -n '2,10p' "$0" >&2; exit 2; }
container=$1 shared=$2 apk_a=$3 apk_b=$4
shift 4
here=$(cd "$(dirname "$0")" && pwd)
serial=${SERIAL:-emulator-5554}
sdk=${ANDROID_HOME:?ANDROID_HOME}
tools=$sdk/build-tools/36.0.0
platform=$sdk/platforms/android-36/android.jar

badging() { "$tools/aapt2" dump badging "$1"; }
package_of() { badging "$1" | sed -n "s/^package: name='\([^']*\)'.*/\1/p"; }
label_of() { badging "$1" | sed -n "s/^application-label:'\(.*\)'$/\1/p"; }

work=$shared/parity
rm -rf "$work/harness" "$work/classes"
mkdir -p "$work/harness" "$work/classes" "$work/apk"
cp -r "$here/lib.sh" "$here/capture.sh" "$here/scenarios.sh" "$here/prefs" "$work/harness/"
"${JAVA_HOME:?JAVA_HOME}/bin/javac" -source 8 -target 8 -Xlint:-options -nowarn -cp "$platform" \
    -d "$work/classes" "$here/A11yDump.java"
JAVA_HOME=$JAVA_HOME PATH=$JAVA_HOME/bin:$PATH "$tools/d8" --min-api 29 --lib "$platform" \
    --output "$work/harness/a11y-dump.jar" "$work/classes/A11yDump.class"
cp "$apk_a" "$work/apk/a.apk"
cp "$apk_b" "$work/apk/b.apk"
pkg_a=$(package_of "$apk_a") pkg_b=$(package_of "$apk_b")
label_a=$(label_of "$apk_a") label_b=$(label_of "$apk_b")

scenarios=("$@")
status=0
capture() { # side self peer
    local side=$1 self=$2 peer=$3 pkg label peer_pkg peer_label
    eval "pkg=\$pkg_$self label=\$label_$self peer_pkg=\$pkg_$peer peer_label=\$label_$peer"
    docker exec "$container" bash "$work/harness/capture.sh" --serial "$serial" \
        --apk "$work/apk/$self.apk" --pkg "$pkg" --label "$label" \
        --peer-apk "$work/apk/$peer.apk" --peer-pkg "$peer_pkg" --peer-label "$peer_label" \
        --out "$work/out/$side" ${scenarios[@]+"${scenarios[@]}"} || status=1
}
capture a a b
capture b b a
# Capture failures are results too; the comparison reports where each stopped.
node "$here/compare.mjs" "$work/out/a" "$work/out/b" --allow "$here/allow-list.json" || exit 1
exit $status
