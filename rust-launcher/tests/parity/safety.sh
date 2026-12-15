# Host-side safety checks for capture.sh, also exercised without a device by
# safety.test.mjs. A successful install is the only source of removal rights.
refuse() { echo "Parity refused: $*" >&2; return 1; }

inspect_apk() {
    local meta
    meta=$("$ANDROID_HOME/build-tools/36.0.0/aapt2" dump badging "$1") || return 1
    PKG=$(sed -n "s/^package: name='\([^']*\)'.*/\1/p" <<< "$meta")
    LABEL=$(sed -n "s/^application-label:'\(.*\)'$/\1/p" <<< "$meta")
    case "$PKG" in
        com.parem.launcher.debug|com.parem.launcher.rust|com.parem.launcher.perfref) ;;
        *) refuse "unexpected application ID"; return 1 ;;
    esac
    if [ "$PKG" = com.parem.launcher.rust ]; then
        grep -q '^native-code:' <<< "$meta" &&
            grep -Fq "uses-permission: name='android.permission.INTERNET'" <<< "$meta" ||
            { refuse "expected the standard Rust launcher build"; return 1; }
    fi
    [ -n "$LABEL" ] && grep -qx 'application-debuggable' <<< "$meta" &&
        grep -Fq "launchable-activity: name='$ACTIVITY'" <<< "$meta" ||
        refuse "expected a debuggable Parem launcher"
}

guard_args() {
    [[ ${PARITY_DISPOSABLE:-} = 1 && ${PARITY_CONTAINER:-} =~ ^[a-zA-Z0-9][a-zA-Z0-9_.-]*$ &&
       $SERIAL =~ ^emulator-[1-9][0-9]{0,4}$ && ${SERIAL#emulator-} -le 65535 ]] ||
       { refuse "require explicit disposable emulator and Docker container"; return 1; }
    local name valid
    for name in "$@"; do
        valid=false
        local known
        for known in "${ALL_SCENARIOS[@]}" "${OPTIONAL_SCENARIOS[@]}"; do
            if [ "$known" = "$name" ]; then valid=true; break; fi
        done
        "$valid" || { refuse "unknown scenario name"; return 1; }
    done
}

guard_device() {
    local users locale
    [ "$(docker inspect --type container --format '{{.HostConfig.NetworkMode}}' "$PARITY_CONTAINER")" = none ] ||
        { refuse "Docker emulator must have networking disabled"; return 1; }
    [ "$(A get-serialno)" = "$SERIAL" ] &&
        { [ "$(sh_ getprop ro.kernel.qemu)" = 1 ] || [ "$(sh_ getprop ro.boot.qemu)" = 1 ]; } &&
        [ "$(sh_ getprop sys.boot_completed)" = 1 ] ||
        { refuse "chosen emulator unavailable"; return 1; }
    users=$(sh_ pm list users) || return 1
    [[ $users =~ ^Users:[[:space:]]+UserInfo\{0:[^}]*\}[[:space:]]+running$ ]] &&
        [ "$(sh_ am get-current-user)" = 0 ] || { refuse "need exactly one owner user"; return 1; }
    locale=$(sh_ settings get system system_locales) || return 1
    if [ -z "$locale" ] || [ "$locale" = null ]; then
        locale=$(sh_ getprop persist.sys.locale) || return 1
        [ -n "$locale" ] || locale=$(sh_ getprop ro.product.locale) || return 1
    fi
    [[ $locale =~ ^en([-_,]|$) ]] || { refuse "use an English emulator"; return 1; }
    guard_packages "$SELF_PKG" "$PEER_PKG"
}

guard_packages() {
    local package inventory
    inventory=$(sh_ pm list packages -u --user 0) || return 1
    if ! grep -Fxq 'package:android' <<< "$inventory" || grep -qvE '^package:[a-zA-Z0-9_.]+$' <<< "$inventory"; then
        refuse "incomplete package inventory"; return 1
    fi
    for package in "$@"; do
        if grep -Fxq "package:$package" <<< "$inventory"; then
            refuse "$package is installed or has retained data"; return 1
        fi
    done
}

installed_path() {
    local path
    path=$(sh_ pm path --user 0 "$1") || return 1
    [[ $path =~ ^package:(/data/app/[a-zA-Z0-9_.+=~/-]+/base\.apk)$ ]] || return 1
    echo "${BASH_REMATCH[1]}"
}

install_owned() {
    local apk=$1 package=$2 digest path result
    # Re-check retained data before *every* install, including cross-imports.
    guard_packages "$package" || return 1
    digest=$(sha256sum < "$apk" | cut -d' ' -f1) || return 1
    result=$(A shell -T pm install -R -t -S "$(stat -c %s "$apk")" < "$apk") || return 1
    [ "$result" = Success ] || { refuse "fresh install failed, $result"; return 1; }
    path=$(installed_path "$package") && [ "$(sh_ sha256sum "$path" | cut -d' ' -f1)" = "$digest" ] ||
        { refuse "cannot verify installed APK"; return 1; }
    printf '%s %s\n' "$digest" "$path" > "$WORK/owned-$package"
}

remove_owned() {
    local package=$1 digest path
    [ -f "$WORK/owned-$package" ] || return 0
    read -r digest path < "$WORK/owned-$package" || return 1
    [ "$(installed_path "$package")" = "$path" ] &&
        [ "$(sh_ sha256sum "$path" | cut -d' ' -f1)" = "$digest" ] ||
        { refuse "install changed; leaving $package alone"; return 1; }
    [ "$(A uninstall "$package")" = Success ] || return 1
    rm "$WORK/owned-$package"
}

remove_export() {
    [ -f "$WORK/owned-export" ] || return 0
    [ "$(sh_ sha256sum "$DOWNLOAD" | cut -d' ' -f1)" = "$(cat "$WORK/owned-export")" ] ||
        { refuse "export changed, leaving it alone"; return 1; }
    sh_ rm "$DOWNLOAD" && rm "$WORK/owned-export"
}

# A handset-sized emulator cannot rotate either launcher. Keep the physical
# display unchanged and only override Android's logical density for this test.
density_override() {
    local info
    info=$(sh_ wm density) || return 1
    if [[ $info =~ ^Physical\ density:\ [0-9]+$ ]]; then echo reset
    elif [[ $info =~ ^Physical\ density:\ [0-9]+[[:space:]]+Override\ density:\ ([0-9]+)$ ]]; then
        echo "${BASH_REMATCH[1]}"
    else refuse "unknown wm density output"; return 1; fi
}

use_tablet_density() {
    local previous
    [[ $1 =~ ^[0-9]+$ && $1 -ge 72 ]] || return 1
    previous=$(density_override) || return 1
    printf '%s %s\n' "$previous" "$1" > "$WORK/density" || return 1
    sh_ wm density "$1" || return 1
    [ "$(density_override)" = "$1" ] || return 1
    DENSITY=$1
}

restore_density() {
    [ -s "$WORK/density" ] || return 0
    local previous applied current
    read -r previous applied < "$WORK/density" || return 1
    current=$(density_override) || return 1
    if [ "$current" != "$previous" ]; then
        [ "$current" = "$applied" ] ||
            { refuse "density was changed outside this test"; return 1; }
        sh_ wm density "$previous" && [ "$(density_override)" = "$previous" ] || return 1
    fi
    rm "$WORK/density"
}

record_recovery() {
    # A disposable container can disappear while its mounted AVD survives.
    # Retain exact ownership evidence for inspection without saving the APKs
    # or issuing cleanup commands against a newly connected emulator.
    local marker
    {
        printf 'container=%s\nserial=%s\n' "$PARITY_CONTAINER" "$SERIAL"
        printf 'probe=%s %s\n' "$(sha256sum < "$JAR" | cut -d' ' -f1)" "$DEVICE_JAR"
        printf 'original_home=%s\noriginal_font=%s\noriginal_night=%s\n' "$ORIGINAL_HOME" "$ORIGINAL_FONT" "$ORIGINAL_NIGHT"
        printf 'original_autorotate=%s\noriginal_rotation=%s\n' "$ORIGINAL_AUTOROTATE" "$ORIGINAL_ROTATION"
        printf '%s\n' "${ORIGINAL_ANIM[@]}"
        if [ -n "$SAVED_DOWNLOAD" ]; then
            printf 'preserved=%s %s\n' "${PARITY_PRESERVE_DOWNLOAD_SHA256:-}" "$SAVED_DOWNLOAD"
        fi
        for marker in "$WORK"/owned-* "$WORK/density"; do
            if [ -f "$marker" ]; then printf '%s=%s\n' "${marker##*/}" "$(cat "$marker")"; fi
        done
    } > "$OUT/recovery.txt" && echo "Inspect $OUT/recovery.txt before reusing this emulator" >&2
}

# Only temporarily move a previous export on explicit checksum opt-in.
# Both moves are no-clobber, and a mismatch leaves the original in place.
preserve_download() {
    local expected=${PARITY_PRESERVE_DOWNLOAD_SHA256:-}
    local name
    for name in "${SCENARIOS[@]}"; do
        [[ "$name" = transfer-* || "$name" = settings-rows ]] || continue
        sh_ "test -d ${DOWNLOAD%/*}" || return 1
        if sh_ "test ! -e $DOWNLOAD"; then return 0; fi
        [[ $expected =~ ^[0-9a-f]{64}$ ]] &&
            [ "$(sh_ sha256sum "$DOWNLOAD" | cut -d' ' -f1)" = "$expected" ] ||
            { refuse "pre-existing Download export; explicit matching PARITY_PRESERVE_DOWNLOAD_SHA256 required"; return 1; }
        SAVED_DOWNLOAD=${DOWNLOAD%/*}/.${DEVICE_WORK##*/}.saved
        echo "Preserving the existing export at $SAVED_DOWNLOAD" >&2
        sh_ "test ! -e $SAVED_DOWNLOAD && mv -nT $DOWNLOAD $SAVED_DOWNLOAD" &&
            sh_ "test ! -e $DOWNLOAD" &&
            [ "$(sh_ sha256sum "$SAVED_DOWNLOAD" | cut -d' ' -f1)" = "$expected" ] || return 1
        return 0
    done
}

restore_download() {
    [ -n "${SAVED_DOWNLOAD:-}" ] || return 0
    [ "$(sh_ sha256sum "$SAVED_DOWNLOAD" | cut -d' ' -f1)" = "$PARITY_PRESERVE_DOWNLOAD_SHA256" ] &&
        sh_ "test ! -e $DOWNLOAD && mv -nT $SAVED_DOWNLOAD $DOWNLOAD" &&
        sh_ "test ! -e $SAVED_DOWNLOAD" &&
        [ "$(sh_ sha256sum "$DOWNLOAD" | cut -d' ' -f1)" = "$PARITY_PRESERVE_DOWNLOAD_SHA256" ] ||
        { refuse "could not restore $SAVED_DOWNLOAD without risking data loss"; return 1; }
    echo "Restored the original export and verified its SHA-256 digest" >&2
}
