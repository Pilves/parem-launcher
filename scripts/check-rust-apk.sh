#!/usr/bin/env bash
# Check the actual package, including release builds where R8 has run.
# Run on Linux with binutils and Android build-tools 35+.
set -euo pipefail
export LC_ALL=C

repo=$(cd "$(dirname "$0")/.." && pwd)
source_file="$repo/app/src/main/java/com/parem/launcher/helper/NativeCore.kt"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [ "$#" -eq 0 ]; then
    echo "Usage: $0 app.apk [app.aab ...]" >&2
    exit 2
fi
sed -nE 's/.*external fun ([A-Za-z0-9]+)\(.*/Java_com_parem_launcher_helper_NativeCore_\1/p' \
    "$source_file" | sort > "$work/expected"
test -s "$work/expected"

for file in "$@"; do
    case "$file" in
        *.aab) prefix=base/lib ;;
        *.apk)
            prefix=lib
            zipalign=$(find "${ANDROID_HOME:-$HOME/Android/Sdk}/build-tools" -name zipalign | sort -V | tail -1)
            "$zipalign" -c -P 16 4 "$file"
            ;;
        *) echo "Expected an APK or bundle: $file" >&2; exit 2 ;;
    esac
    for abi in arm64-v8a armeabi-v7a x86 x86_64; do
        case "$abi" in
            arm64-v8a) machine=AArch64 ;;
            armeabi-v7a) machine=ARM ;;
            x86) machine='Intel 80386' ;;
            x86_64) machine='Advanced Micro Devices X86-64' ;;
        esac
        lib="$work/$abi.so"
        unzip -p "$file" "$prefix/$abi/libparem_core.so" > "$lib"
        readelf -hW "$lib" | grep -E "Machine: +$machine$" >/dev/null
        readelf -lW "$lib" | awk '$1 == "LOAD" { print $NF }' > "$work/alignments"
        test -s "$work/alignments"
        while read -r alignment; do
            if (( alignment < 16384 )); then
                echo "FAIL: $file $abi LOAD alignment $alignment is below 16 KiB" >&2
                exit 1
            fi
        done < "$work/alignments"
        nm -D --defined-only "$lib" | awk '$3 ~ /^Java_/ { print $3 }' | sort > "$work/actual"
        diff -u "$work/expected" "$work/actual"
    done
    echo "OK: $file contains all four Rust libraries with 16 KiB alignment and the expected JNI exports"
done
