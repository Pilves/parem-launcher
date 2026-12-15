# Device helpers for capture.sh. Sourced, not run. Needs bash, coreutils, mawk
# and Docker on the host. Elements are found by visible text
# or content description in the uiautomator dump, never by id or fixed position.

: "${SERIAL:?}" "${PKG:?}" "${WORK:?}"
CUR="$WORK/current.xml"
TIMEOUT_S=${PARITY_TIMEOUT:-25}

A() {
    # Never drain the caller's input (for example the settings-row loop).
    # shell -T is used only when streaming the APK or accessibility helper.
    local -a cmd=(timeout --kill-after=5s 90s docker exec -i "$PARITY_CONTAINER" adb -s "$SERIAL")
    if [ "$1" = shell ] && [ "${2:-}" = -T ]; then "${cmd[@]}" "$@"
    else "${cmd[@]}" "$@" < /dev/null; fi
}
sh_() {
    case "$1" in input|settings|cmd|am|appops|run-as) FRESH_DUMP=no ;; esac
    A shell "$@" | tr -d '\r'
}
# Reuse an observation only for consecutive checks without input in between.
# A saved step always takes a fresh, settled capture.
recent_dump() { [ "${FRESH_DUMP:-no}" = yes ] && (( SECONDS - DUMP_SECOND < 2 )); }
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
        if sh_ CLASSPATH="$DEVICE_JAR" app_process / A11yDump "${1:-once}" > "$CUR" 2> "$WORK/dump.log" &&
            grep -q '</hierarchy>' "$CUR"; then
            if dismiss_system_dialog; then continue; fi
            FRESH_DUMP=yes DUMP_SECOND=$SECONDS
            return 0
        fi
        sleep 0.5
    done
    die "accessibility dump failed: $(tail -3 "$WORK/dump.log")"
}

# find_node KIND VALUE [NTH] prints "x y" of the centre of the NTH (default 1)
# matching node with a non-empty area. KIND: text, desc, textstart, descstart,
# textcontains, any (text or desc), res (resource id; only for system dialogs),
# app (result label, excluding the query field), scrollable (VALUE ignored).
# Attribute values are unescaped before matching.
find_node() {
    awk -v kind="$1" -v want="$2" -v nth="${3:-1}" \
        -v min_height="${MIN_TARGET_HEIGHT:-1}" -v fraction="${TAP_FRACTION:-0.5}" '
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
        $0 = " " $0
        if (attr($0, "visible") == "false") next
        t = attr($0, "text"); d = attr($0, "content-desc"); ok = 0
        if (kind == "text") ok = (t == want)
        else if (kind == "app") ok = (t == want && attr($0, "class") == "android.widget.TextView")
        else if (kind == "desc") ok = (d == want)
        else if (kind == "any") ok = (t == want || d == want)
        else if (kind == "textstart") ok = (index(t, want) == 1)
        else if (kind == "descstart") ok = (index(d, want) == 1)
        else if (kind == "textcontains") ok = (index(tolower(t), tolower(want)) > 0)
        else if (kind == "res") ok = (attr($0, "resource-id") == want)
        else if (kind == "scrollable") ok = (attr($0, "scrollable") == "true")
        if (!ok) next
        b = attr($0, "bounds"); gsub(/[\[\]]/, ",", b); split(b, n, ",")
        # "[x1,y1][x2,y2]" splits into "", x1, y1, "", x2, y2, ""
        if (n[5] <= n[2] || n[6] - n[3] < min_height) next
        if (kind == "scrollable") {
            # The largest scrollable area, as "x top bottom".
            a = (n[5] - n[2]) * (n[6] - n[3])
            if (a > best) { best = a; out = sprintf("%d %d %d", (n[2] + n[5]) / 2, n[3], n[6]) }
            next
        }
        if (++seen == nth) { printf "%d %d\n", n[2] + (n[5] - n[2]) * fraction, (n[3] + n[6]) / 2; exit }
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
    if recent_dump && has "$@"; then return 0; fi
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
    # A row just peeking out beneath a system bar can still report visible.
    # Scroll until at least 32 dp of the touch target is exposed.
    local MIN_TARGET_HEIGHT=$((DENSITY / 5))
    recent_dump || dump || return 1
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
# Kotlin home labels only occupy part of the row. The Rust slot can take the
# full width, so the middle of the right edge can open an app menu. Choose the
# largest empty gap along the right side, ignoring the screen gesture layer.
background_point() {
    awk -v w="$1" -v h="$2" '
    BEGIN { RS = "<node "; x = int(w * 0.87) }
    NR > 1 && /visible="true"/ && /(clickable|long-clickable)="true"/ {
        if (!match($0, /bounds="[^"]+"/)) next
        b = substr($0, RSTART + 8, RLENGTH - 9); gsub(/[\[\]]/, ",", b); split(b, n, ",")
        if (n[2] > x || n[5] < x || n[6] - n[3] > h * 0.75) next
        for (i = 12; i <= 88; ++i) if (i*h/100 >= n[3] && i*h/100 <= n[6]) blocked[i] = 1
    }
    END {
        for (i = 12; i <= 88; ++i) {
            if (blocked[i]) run = 0; else ++run
            if (run > best) { best = run; y = i - (run-1)/2 }
        }
        if (best >= 4) printf "%d %d\n", x, y*h/100
    }' "$CUR"
}
long_press_background() {
    local w h p
    recent_dump || dump
    grep -Fq "package=\"$PKG\"" "$CUR" || { die "expected launcher in front"; return 1; }
    read -r w h <<< "$(screen_size)"
    if [ "$(rotation)" = 1 ] || [ "$(rotation)" = 3 ]; then local t=$w; w=$h; h=$t; fi
    p=$(background_point "$w" "$h")
    [ -n "$p" ] || { die "no empty home background"; return 1; }
    sh_ input swipe $p $p 900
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
    local prev now i
    dump settle || return 1
    if ! grep -Fxq no-cache-reset "$WORK/dump.log"; then
        if grep -Fxq unsettled "$WORK/dump.log"; then echo unsettled >> "$WORK/noise.txt"; fi
        return 0
    fi
    prev=$(md5sum < "$CUR")
    for i in $(seq 2 12); do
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
