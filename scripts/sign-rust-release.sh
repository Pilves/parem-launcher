#!/usr/bin/env bash
# Sign a checked Gradle output, never a standalone test package. The tag
# workflow supplies just one signing identity to each production invocation.
set -euo pipefail
umask 077
export LC_ALL=C

usage() {
    echo "Usage: $0 --test|--production full-apk|play-bundle|play-apk" >&2
    exit 2
}

[[ $# == 2 ]] || usage
mode=$1
root=rust-launcher/build/outputs
case $2 in
    full-apk)
        input=$root/apk/full/release/rust-launcher-full-release-unsigned.apk
        expected=e3f739b2acf8094cbd61fe6016c532d6b102af36f8fb3b083c89dd78cf0fbc0f
        output=full.apk ;;
    play-bundle)
        input=$root/bundle/playRelease/rust-launcher-play-release.aab
        expected=d3fc30bc9317905dcd74c39855da71a7f3ef338575ff967e0e3ae20fb002f494
        output=play.aab ;;
    play-apk)
        [[ $mode == --test ]] || usage
        input=$root/apk/play/release/rust-launcher-play-release-unsigned.apk
        output=play.apk ;;
    *) usage ;;
esac
[[ -s $input ]] || { echo "Missing $input" >&2; exit 1; }
tmp=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/parem-key.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
key=$tmp/key
case $mode in
    --test)
        export KEYSTORE_PASSWORD=android KEY_PASSWORD=android KEY_ALIAS=androiddebugkey
        keytool -genkeypair -keystore "$key" -storepass:env KEYSTORE_PASSWORD -alias "$KEY_ALIAS" \
            -keyalg RSA -keysize 2048 -validity 30 -dname 'CN=Android Debug,O=Android,C=US'
        dest=build/test-signed ;;
    --production)
        : "${KEYSTORE_BASE64:?}" "${KEYSTORE_PASSWORD:?}" "${KEY_ALIAS:?}" "${KEY_PASSWORD:?}"
        printf '%s' "$KEYSTORE_BASE64" | base64 --decode >"$key"
        unset KEYSTORE_BASE64
        dest=build/signed ;;
    *) usage ;;
esac

digest=$(keytool -exportcert -keystore "$key" -alias "$KEY_ALIAS" -storepass:env KEYSTORE_PASSWORD |
    sha256sum | cut -d' ' -f1)
if [[ $mode == --production && $digest != "$expected" ]]; then
    echo "Refusing to sign $output with an unexpected certificate" >&2
    exit 1
fi

if [[ $output == *.apk ]]; then
    signer="${ANDROID_HOME:?}/build-tools/36.0.0/apksigner"
    "$signer" sign --ks "$key" --ks-key-alias "$KEY_ALIAS" --ks-pass env:KEYSTORE_PASSWORD \
        --key-pass env:KEY_PASSWORD --v4-signing-enabled false --out "$tmp/$output" "$input"
    actual=$("$signer" verify --print-certs "$tmp/$output" |
        awk '/^Signer #[0-9]+ certificate SHA-256 digest:/ {print $NF}')
    [[ $actual == "$digest" ]] || { echo "Unexpected APK signer" >&2; exit 1; }
else
    jarsigner -keystore "$key" -storepass:env KEYSTORE_PASSWORD -keypass:env KEY_PASSWORD \
        -signedjar "$tmp/$output" "$input" "$KEY_ALIAS"
    # Trust the pinned certificate and require its signature on every entry.
    jarsigner -verify -strict -keystore "$key" -storepass:env KEYSTORE_PASSWORD "$tmp/$output" "$KEY_ALIAS"
fi

mkdir -p "$dest"
mv "$tmp/$output" "$dest/$output"
echo "Verified $dest/$output with certificate SHA-256 $digest"
