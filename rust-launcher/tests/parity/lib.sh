# Device helpers for capture.sh. Sourced, not run. Needs bash, coreutils, mawk
# and adb: what the emulator container has. Elements are found by visible text
# or content description in the uiautomator dump, never by id or fixed position.

: "${SERIAL:?}" "${PKG:?}" "${WORK:?}"
CUR="$WORK/current.xml"
DEVICE_XML=/data/local/tmp/parity-ui.xml
TIMEOUT_S=${PARITY_TIMEOUT:-25}

A() { timeout --kill-after=5s 90s adb -s "$SERIAL" "$@"; }
sh_() { A shell "$@" | tr -d '\r'; }
log() { printf '  %s\n' "$*" >&2; }
die() {
    log "FAIL: $*"
    [ -s "$CUR" ] && log "screen texts: $(texts | tr '\n' '|' | cut -c1-600)"
    return 1
}

# A system dialog ("System UI isn't responding") belongs to the emulator, not
# the app under test. Close it and note it, so it does not land in a capture.
dismiss_system_dialog() {
    if grep -q 'resource-id="android:id/aerr_wait"' "$CUR"; then
        echo "system-anr-dialog" >> "$WORK/noise.txt"
        tap_at "$(find_node res android:id/aerr_wait)"
        return 0
    fi
    return 1
}

# Push the accessibility dumper once per device session (capture.sh does it).
dump() {
    local i
    for i in 1 2 3 4 5; do
        if sh_ CLASSPATH=/data/local/tmp/parity-a11y.jar app_process / A11yDump "$DEVICE_XML" > "$WORK/dump.log" 2>&1 &&
            A exec-out cat "$DEVICE_XML" > "$CUR" 2> /dev/null &&
            grep -q '</hierarchy>' "$CUR"; then
            if dismiss_system_dialog; then continue; fi
            return 0
        fi
        sleep 0.5
    done
    die "accessibility dump failed: $(tail -3 "$WORK/dump.log")"
}

# find_node KIND VALUE [NTH] prints "x y" of the centre of the NTH (default 1)
# matching node with a non-empty area. KIND: text, desc, textstart, descstart,
# textcontains, any (text or desc), res (resource id; only for system dialogs),
# scrollable (VALUE ignored). Attribute values are unescaped before matching.
find_node() {
    awk -v kind="$1" -v want="$2" -v nth="${3:-1}" '
    function attr(rec, name,   i, s, j) {
        i = index(rec, " " name "=\"")
        if (i == 0) return ""
        s = substr(rec, i + length(name) + 3)
        j = index(s, "\"")
        return unescape(substr(s, 1, j - 1))
    }
    function unescape(s) {
        gsub(/&lt;/, "<", s); gsub(/&gt;/, ">", s); gsub(/&quot;/, "\"", s)
        gsub(/&apos;/, "\047", s); gsub(/&#10;/, "\n", s); gsub(/&amp;/, "\\&", s)
        return s
    }
    BEGIN { RS = "<node " }
    NR > 1 {
        t = attr($0, "text"); d = attr($0, "content-desc"); ok = 0
        if (kind == "text") ok = (t == want)
        else if (kind == "desc") ok = (d == want)
        else if (kind == "any") ok = (t == want || d == want)
        else if (kind == "textstart") ok = (index(t, want) == 1)
        else if (kind == "descstart") ok = (index(d, want) == 1)
        else if (kind == "textcontains") ok = (index(t, want) > 0)
        else if (kind == "res") ok = (attr($0, "resource-id") == want)
        else if (kind == "scrollable") ok = (attr($0, "scrollable") == "true")
        if (!ok) next
        b = attr($0, "bounds"); gsub(/[\[\]]/, ",", b); split(b, n, ",")
        # "[x1,y1][x2,y2]" splits into "", x1, y1, "", x2, y2, ""
        if (n[5] <= n[2] || n[6] <= n[3]) next
        if (kind == "scrollable") {
            # The largest scrollable area, as "x top bottom".
            a = (n[5] - n[2]) * (n[6] - n[3])
            if (a > best) { best = a; out = sprintf("%d %d %d", (n[2] + n[5]) / 2, n[3], n[6]) }
            next
        }
        if (++seen == nth) { printf "%d %d\n", (n[2] + n[5]) / 2, (n[3] + n[6]) / 2; exit }
    }
    END { if (out != "") print out }' "$CUR"
}

texts() {
    grep -o ' text="[^"]*"\| content-desc="[^"]*"' "$CUR" | grep -v '=""' | sed 's/^ //'
}

has() { [ -n "$(find_node "$@")" ]; }

tap_at() { [ -n "$1" ] && sh_ input tap $1; }

# wait_for KIND VALUE: poll the hierarchy until the node shows.
wait_for() {
    local end=$((SECONDS + TIMEOUT_S))
    while :; do
        dump || return 1
        has "$@" && return 0
        [ $SECONDS -ge $end ] && { die "timed out waiting for $1 \"$2\""; return 1; }
        sleep 0.3
    done
}

wait_gone() {
    local end=$((SECONDS + TIMEOUT_S))
    while :; do
        dump || return 1
        has "$@" || return 0
        [ $SECONDS -ge $end ] && { die "timed out waiting for $1 \"$2\" to go"; return 1; }
        sleep 0.3
    done
}

# Scroll the largest scrollable area down, then up, until the node shows.
scroll_to() {
    local dir before x top bottom i
    dump || return 1
    for dir in down up; do
        for i in $(seq 1 30); do
            has "$@" && return 0
            read -r x top bottom <<< "$(find_node scrollable x)"
            [ -n "$x" ] || break 2
            local a=$((top + (bottom - top) * 3 / 4)) b=$((top + (bottom - top) / 4))
            before=$(md5sum < "$CUR")
            if [ $dir = down ]; then sh_ input swipe "$x" $a "$x" $b 500; else sh_ input swipe "$x" $b "$x" $a 500; fi
            settle || return 1
            [ "$(md5sum < "$CUR")" = "$before" ] && break
        done
    done
    has "$@" || die "could not scroll to $1 \"$2\""
}

tap() {
    wait_for "$@" || return 1
    tap_at "$(find_node "$@")"
}

long_press() {
    wait_for "$@" || return 1
    local p
    p=$(find_node "$@")
    sh_ input swipe ${p% *} ${p#* } ${p% *} ${p#* } 900
}

# Gestures act on the whole screen, so they use screen fractions.
screen_size() { sh_ wm size | awk -F'[ x]' '/Override/ {o = $3 " " $4} /Physical/ {p = $3 " " $4} END {print (o ? o : p)}'; }
swipe_screen() { # from_x from_y to_x to_y as percent of width/height
    local w h
    read -r w h <<< "$(screen_size)"
    # Landscape swaps the axes the display reports.
    if [ "$(rotation)" = 1 ] || [ "$(rotation)" = 3 ]; then local t=$w; w=$h; h=$t; fi
    sh_ input swipe $((w * $1 / 100)) $((h * $2 / 100)) $((w * $3 / 100)) $((h * $4 / 100)) 300
}
long_press_background() {
    local w h
    read -r w h <<< "$(screen_size)"
    if [ "$(rotation)" = 1 ] || [ "$(rotation)" = 3 ]; then local t=$w; w=$h; h=$t; fi
    # The right edge at mid height is empty space on every Parem home layout
    # (SmokeTest.homeQuickFocusStartsWithoutShorteningAnActiveSession).
    sh_ input swipe $((w - 20)) $((h / 2)) $((w - 20)) $((h / 2)) 900
}
rotation() { grep -o '<hierarchy rotation="[0-9]"' "$CUR" | grep -o '[0-9]'; }

key() { sh_ input keyevent "KEYCODE_$1"; }

# input text needs spaces as %s and shell metacharacters quoted.
type_text() {
    local s=${1// /%s}
    sh_ input text "'$s'"
}

foreground() {
    sh_ dumpsys activity activities | awk '/topResumedActivity/ {print $3; exit}'
}

wait_foreground() { # package
    local end=$((SECONDS + TIMEOUT_S))
    while :; do
        case "$(foreground)" in "$1"/*) return 0 ;; esac
        [ $SECONDS -ge $end ] && { die "timed out waiting for $1 in front (front: $(foreground))"; return 1; }
        sleep 0.3
    done
}

# Wait until two dumps in a row are the same: the screen has settled. The clock
# changes once a minute, so a mismatch is retried, not treated as failure.
settle() {
    local prev="" now i
    for i in $(seq 1 12); do
        dump || return 1
        now=$(md5sum < "$CUR")
        [ "$now" = "$prev" ] && return 0
        prev=$now
        sleep 0.2
    done
    echo "unsettled" >> "$WORK/noise.txt"
}

prefs_dir() { echo "/data/data/$PKG/shared_prefs"; }

# Every preferences file the app has, as "== name" headers followed by the
# file. Missing directory gives an empty capture.
read_prefs() {
    sh_ "run-as $PKG sh -c 'cd shared_prefs 2>/dev/null || exit 0; for f in *.xml; do [ -f \$f ] && { echo == \$f; cat \$f; echo; }; done'"
}

write_prefs() { # local file -> shared_prefs/com.parem.launcher.xml
    local data
    data=$(base64 -w0 < "$1")
    sh_ "run-as $PKG sh -c 'mkdir -p shared_prefs && echo $data | base64 -d > shared_prefs/com.parem.launcher.xml'"
    [ "$(sh_ run-as "$PKG" cat shared_prefs/com.parem.launcher.xml | md5sum)" = "$(md5sum < "$1")" ] ||
        die "preferences were not written"
}

incidents() {
    {
        sh_ logcat -b events -d -s am_crash:I am_anr:I | grep -F "$PKG" || true
        sh_ logcat -b crash -d | grep -F "$PKG" || true
    } | sort -u
}
