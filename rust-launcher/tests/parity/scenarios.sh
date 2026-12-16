# Parity scenarios, sourced by capture.sh. Each scenario_<name> runs under
# set -e in a subshell: the first failing command ends it, and the step that
# was reached is the result. Steps name what the user sees, and every action
# waits for what it should show before the next one.
#
# Taken from the Kotlin app and SmokeTest.kt, ordered by what a user notices
# first.
ALL_SCENARIOS=(
    first-run upgraded drawer-search queries app-menu hide-rename home-slots
    settings-rows settings-toggles appearance transfer-self transfer-cross wellbeing back-home
    rotation process-death
)
OPTIONAL_SCENARIOS=(camera-actions)

HERE_PREFS="$HERE/prefs"

# step NAME: settle, then record hierarchy, screenshot, preferences, focus
# state and any new crash or ANR.
step() {
    local n base
    n=$(($(cat "$SCENARIO_DIR/.count" 2> /dev/null || echo 0) + 1))
    echo "$n" > "$SCENARIO_DIR/.count"
    base="$SCENARIO_DIR/$(printf %02d "$n")-$1"
    log "step $n $1"
    # An Undo snackbar is transient. Its just-observed tree is the evidence.
    if [ "${2:-}" != transient ]; then settle; fi
    cp "$CUR" "$base.xml"
    # These are independent reads from one settled screen. Collect them
    # together so timestamps, IME state and screenshots describe the same step.
    local jobs=() job failed=0
    A exec-out screencap -p > "$base.png" & jobs+=("$!")
    read_prefs > "$base.prefs.txt" & jobs+=("$!")
    incidents > "$WORK/incidents.now" & jobs+=("$!")
    {
        echo "foreground=$(foreground)"
        echo "ime=$(sh_ dumpsys input_method | awk -F= '/mInputShown=/ {print $2; exit}')"
        echo "time_ms=$(sh_ date +%s%3N)"
        echo "pkg=$PKG"
        echo "density=$DENSITY"
    } > "$base.meta.txt"
    for job in "${jobs[@]}"; do wait "$job" || failed=1; done
    [ "$failed" = 0 ] && [ -s "$base.png" ] || { die "incomplete step evidence"; return 1; }
    comm -13 "$WORK/incidents.seen" "$WORK/incidents.now" > "$base.incidents.txt"
    cp "$WORK/incidents.now" "$WORK/incidents.seen"
    echo "$n-$1" > "$SCENARIO_DIR/.last"
}

# fresh [PREFS_FIXTURE|-] [home|nohome]: clean install, preferences written
# before first start, then the app in front.
fresh() {
    local prefs=${1:--} mode=${2:-home} i
    install_owned "$APK" "$PKG"
    for i in $(seq 1 50); do
        sh_ run-as "$PKG" true > /dev/null 2>&1 && break
        sleep 0.2
    done
    incidents > "$WORK/incidents.seen"
    [ "$prefs" = - ] || write_prefs "$HERE_PREFS/$prefs.xml"
    if [ "$mode" = home ]; then
        sh_ cmd package set-home-activity "$PKG/$ACTIVITY" > /dev/null
        key HOME
    else
        sh_ am start -W -n "$PKG/$ACTIVITY" > /dev/null
    fi
    wait_foreground "$PKG"
}

# Wait until another app is in front.
wait_away() {
    local end=$((SECONDS + TIMEOUT_S))
    while case "$(foreground)" in "$PKG"/*) true ;; *) false ;; esac; do
        [ $SECONDS -ge $end ] && { die "still in front"; return 1; }
        sleep 0.3
    done
}

home() {
    key HOME
    wait_foreground "$PKG"
    settle
}

# A swipe that lands while home is still coming back is lost; try again.
open_drawer() {
    local i
    for i in 1 2 3; do
        recent_dump || settle
        swipe_screen 50 75 50 25
        TIMEOUT_S=6 wait_for desc "Search apps…" 2> /dev/null && return 0
    done
    wait_for desc "Search apps…"
}

# Tap the field first: whether it already has focus and a keyboard is up
# depends on settings and on how the screen was reached.
search() {
    # AppCompat uses "Clear query" in a normal drawer, "Clear search"
    # in the picker. The exact descriptions are compared in the captures.
    if has desc "Clear query"; then tap desc "Clear query"
    elif has desc "Clear search"; then tap desc "Clear search"; fi
    tap desc "Search apps…"
    type_text "$1"
}

open_settings() {
    # Needed on direct entry after a fresh install or a role change.
    recent_dump || dump
    long_press_background
    tap text Settings
    # Returning from the hidden list may preserve a scrolled position. Both
    # headings remain in the Settings tree when either is off screen.
    local end=$((SECONDS + TIMEOUT_S))
    while :; do
        dump || return 1
        if grep -Fq "package=\"$PKG\"" "$CUR" &&
           grep -Fq 'text="Calm&#10;' "$CUR" &&
           grep -Fq 'text="About Parem Launcher&#10;' "$CUR"; then return 0; fi
        [ "$SECONDS" -ge "$end" ] && { die "timed out waiting for Settings"; return 1; }
        sleep 0.3
    done
}

# ---------------------------------------------------------------- scenarios

scenario_first-run() {
    fresh - nohome
    wait_for text "Make Parem your home screen"
    step onboarding-home
    tap text "Set as home screen"
    wait_for text "Set as default"
    step role-dialog
    tap text "$LABEL"
    tap text "Set as default"
    wait_for text "Calm phone (optional)"
    step onboarding-calm
    tap text "Feature guide (optional)"
    step feature-guide-expanded
    scroll_to text Done
    tap text Done
    wait_for any "Long press to select app"
    step home
    open_drawer
    step drawer-first-open
}

scenario_upgraded() {
    fresh upgraded
    settle
    step start
    # 6.0 shows the onboarding again to users who saw version 2.
    if has text "Not now"; then
        tap text "Not now"
        step onboarding-not-now
    fi
    if has text "Calm phone (optional)"; then
        scroll_to text Done
        tap text Done
    fi
    wait_for text Texts
    step home
    tap text Tools
    wait_for text Clock
    step folder-open
    key BACK
    wait_for text Texts
    open_drawer
    step drawer
    search Agenda
    wait_for app Agenda
    step drawer-renamed
    search Videos
    wait_for app Videos
    step drawer-renamed-2
    search Music
    step drawer-hidden-not-listed
}

scenario_drawer-search() {
    fresh returning
    step home
    open_drawer
    step drawer
    # Several matches: the list filters and nothing opens by itself.
    search Ca
    step query-ca
    search Settings
    wait_foreground com.android.settings
    step auto-launched
    home
    step home-again
}

# An optional action check for the stock emulator's camera. The observer
# connects before the drawer is opened and remains connected through dispatch.
camera_action() {
    local action=$1 output="$SCENARIO_DIR/$1.a11y.txt" pid end
    wait_foreground "$PKG" || return 1
    wait_for any "Long press to select app" || return 1
    A shell CLASSPATH="$DEVICE_JAR" app_process / A11yDump camera "$PKG" "$action" > "$output" 2>&1 &
    pid=$!
    end=$((SECONDS + TIMEOUT_S))
    until grep -qx ready "$output" 2> /dev/null; do
        if ! kill -0 "$pid" 2> /dev/null || [ $SECONDS -ge $end ]; then
            wait "$pid" || true
            die "Camera observer did not start"
            return 1
        fi
        sleep 0.1
    done
    swipe_screen 50 75 50 25
    wait "$pid" && grep -qx "performed=$action" "$output" ||
        { die "Camera node $action failed; see $action.a11y.txt"; return 1; }
}

scenario_camera-actions() {
    sh_ pm path --user 0 com.android.camera2 | grep -q '^package:' ||
        { die "expected the stock Android Camera"; return 1; }
    fresh returning
    camera_action long-click
    wait_for text "Hide from app list"
    step camera-menu
    home
    camera_action click
    wait_foreground com.android.camera2
    step camera-opened
    home
}

scenario_queries() {
    fresh returning
    open_drawer
    local q
    for q in "2+2" "12*(3+4)" "5 km to mi" "100 eur in usd" "+3725551234" "example.com" "weather tomorrow" "focus"; do
        search "$q"
        step "query-$(printf %s "$q" | tr -c 'a-zA-Z0-9' '-')"
    done
    search "+3725551234"
    key ENTER
    wait_away
    step dial-launched
    home
    open_drawer
    search "example.com"
    key ENTER
    wait_away
    step web-launched
    home
}

# Long-press an app in the drawer for its menu. Scrolled to, not searched:
# a single match opens by itself.
drawer_menu() {
    open_drawer
    scroll_to text "$1"
    long_press text "$1"
    wait_for text "Hide from app list"
}

scenario_app-menu() {
    fresh returning
    drawer_menu Clock
    step drawer-menu
    tap desc "Time limit, No limit"
    step time-limit-no-usage-access
    key BACK
    home
    long_press any "Long press to select app"
    step empty-slot-menu
    key BACK
    long_press_background
    step home-menu
    key BACK
    step home
}

scenario_hide-rename() {
    fresh returning
    drawer_menu Clock
    tap text "Hide from app list"
    step hidden
    search Clock
    step search-hidden-app
    home
    open_settings
    scroll_to desc "Hidden apps"
    step settings-hidden-count
    tap desc "Hidden apps"
    wait_for text Clock
    step hidden-list
    long_press text Clock
    wait_for text "Show in app list"
    step hidden-menu
    tap text "Show in app list"
    step unhidden
    home
    drawer_menu Clock
    tap text Rename
    wait_for text "Rename in app list"
    step rename-sheet
    type_text Alarm
    step rename-typed
    tap text Save
    wait_gone text "Rename in app list"
    step renamed
    search Alarm
    step search-renamed
}

# The picker reached from a home slot may automatically take a sole match.
pick_app() {
    search "$1"
    # The input may already have selected a sole match. The pre-input dump
    # still shows the picker, so re-check before tapping any app with this name.
    settle
    if has desc "Search apps…"; then
        local point
        point=$(find_node app "$1")
        [ -n "$point" ] || die "picker did not show $1"
        tap_at "$point"
    fi
    wait_gone desc "Search apps…"
}

scenario_home-slots() {
    fresh returning
    long_press any "Long press to select app"
    tap text "Select app"
    wait_for desc "Search apps…"
    step picker
    pick_app Clock
    wait_for text Clock
    step slot1-clock
    long_press any "Long press to select app"
    tap text "Select app"
    wait_for desc "Search apps…"
    pick_app Settings
    wait_for text Settings
    step slot2-settings
    # Reorder: slot 1 becomes Settings and slot 2 Clock.
    long_press text Clock
    tap text "Change app"
    wait_for desc "Search apps…"
    pick_app Settings
    step slot1-changed
    long_press text Settings 2
    tap text "Change app"
    wait_for desc "Search apps…"
    pick_app Clock
    step slots-swapped
    long_press text Settings
    tap text "Remove from home"
    # Snackbar text can be capitalized by Material. Use the same observed
    # coordinates for the tap, without starting another accessibility dump.
    dump fast
    wait_for textcontains Undo
    local undo
    undo=$(find_node textcontains Undo)
    step slot1-removed transient
    tap_at "$undo"
    wait_for text Settings
    step slot1-restored
    long_press text Settings
    tap textstart Rename
    wait_for text "Rename on home"
    step home-rename-sheet
    type_text Setup
    step home-rename-typed
    tap text Save
    wait_for text Setup
    step slot1-renamed
    long_press text Setup
    tap text "Remove from home"
    wait_gone text Setup
    step slot1-cleared
}

# Every row in the order the Kotlin settings screen lists it.
SETTINGS_ROWS=(
    "Screen time access" "App limits" "Focus mode" "Grayscale" "Quiet notifications"
    "Apps on home screen" "Clock and date" "App alignment" "Lock home layout" "Show icons"
    "Widget placement" "Weather" "Auto show keyboard" "Contact search" "Search history"
    "Hidden apps" "Open single match automatically" "Swipe left action" "Swipe right action"
    "Swipe down for" "Double tap action" "Lock without accessibility (PIN after every lock)"
    "Gesture letters" "Theme mode" "Text size" "Font" "Daily new wallpaper"
    "Wallpaper source, opens in browser" "Dim wallpaper" "Status bar" "App info"
    "Default home app" "About Parem Launcher" "Export settings" "Import settings"
    "Crash reports" "GitHub" "Privacy"
)

# Back to the settings list from wherever a row led: a sheet, another app or
# a system screen.
back_to_settings() {
    local i
    for i in 1 2 3 4 5; do
        # The whole list is in the tree, scrolled off or not; a sheet over it
        # is the active window instead.
        case "$(foreground)" in
            "$PKG"/*)
                recent_dump || dump
                grep -Fq 'text="About Parem Launcher&#10;' "$CUR" && return 0 ;;
        esac
        key BACK
        settle
    done
    case "$(foreground)" in "$PKG"/*) dump; grep -Fq 'text="About Parem Launcher&#10;' "$CUR" && return 0 ;; esac
    die "did not return from row"
}

tap_setting() {
    # The left-hand label is a separate link to the wallpaper source.
    local TAP_FRACTION=0.5
    if [ "$1" = "Daily new wallpaper" ]; then TAP_FRACTION=0.8; fi
    tap any "$1"
}

scenario_settings-rows() {
    fresh returning
    open_settings
    step settings-top
    local row missing=0
    for row in "${SETTINGS_ROWS[@]}"; do
        scroll_to any "$row" || { step "missing-$(slug "$row")"; missing=1; continue; }
        step "row-$(slug "$row")"
        if [ "$row" = "Export settings" ]; then begin_export; fi
        tap_setting "$row"
        step "opened-$(slug "$row")"
        if [ "$row" = "Export settings" ]; then record_export; remove_export; fi
        if [ "$row" = "Default home app" ]; then
            # The reference launcher first sends a HOME intent to reset the
            # role chooser. Back from Android's defaults page can therefore
            # land on Home. Compare that destination before re-entering.
            key BACK
            wait_foreground "$PKG"
            step returned-default-home-app
            if ! grep -Fq 'text="About Parem Launcher&#10;' "$CUR"; then open_settings; fi
        fi
        back_to_settings
    done
    return "$missing"
}

slug() { printf %s "$1" | tr 'A-Z' 'a-z' | tr -c 'a-z0-9' '-' | sed 's/--*/-/g; s/-$//'; }

scenario_appearance() {
    fresh returning
    open_settings
    scroll_to desc "Theme mode"
    tap desc "Theme mode"
    step theme-sheet
    tap text Light
    scroll_to desc "Theme mode"
    step theme-light
    tap desc "Theme mode"
    tap text System
    scroll_to desc "Theme mode"
    step theme-system
    sh_ cmd uimode night yes > /dev/null
    scroll_to desc "Theme mode"
    step theme-system-dark
    sh_ cmd uimode night no > /dev/null
    scroll_to desc "Text size"
    tap desc "Text size"
    step text-size-sheet
    tap text Smaller
    scroll_to desc "Text size"
    step text-smaller
    tap desc "Text size"
    tap text Larger
    scroll_to desc "Text size"
    step text-larger
    scroll_to desc Font
    tap desc Font
    step font-sheet
    tap text Serif
    scroll_to desc Font
    step font-serif
    tap desc Font
    tap text Monospace
    scroll_to desc Font
    step font-monospace
    home
    step home-larger-monospace
    open_drawer
    step drawer-larger-monospace
    home
    sh_ settings put system font_scale 1.3
    settle
    step home-system-font-1.3
    open_drawer
    step drawer-system-font-1.3
    sh_ settings put system font_scale 1.0
    home
}

# Android's emulated Downloads mount reports its own uid for every file.
# Require our fresh install in front and no target file immediately before the
# export action, then keep the exact generated bytes and verify their digest.
begin_export() {
    [ -s "$WORK/owned-$PKG" ] || return 1
    wait_foreground "$PKG" || return 1
    sh_ "test ! -e $DOWNLOAD" || { die "export path already exists"; return 1; }
    touch "$WORK/requested-export"
}

record_export() {
    [ -f "$WORK/requested-export" ] || return 1
    local end=$((SECONDS + TIMEOUT_S)) digest
    until sh_ "test -s $DOWNLOAD"; do
        [ $SECONDS -ge $end ] && { die "no export file"; return 1; }
        sleep 0.3
    done
    A exec-out cat "$DOWNLOAD" > "$SCENARIO_DIR/export.json" || return 1
    [ -s "$SCENARIO_DIR/export.json" ] || { die "empty export"; return 1; }
    digest=$(sha256sum < "$SCENARIO_DIR/export.json" | cut -d' ' -f1) || return 1
    [ "$digest" = "$(sh_ sha256sum "$DOWNLOAD" | cut -d' ' -f1)" ] ||
        { die "export changed during capture"; return 1; }
    echo "$digest" > "$WORK/owned-export"
    rm "$WORK/requested-export"
}

# Export in this app, then import into a clean install of IMPORTER (this app
# or the peer). compare.mjs checks that the peer imports this app's file into
# the same stored preferences as this app does.
transfer() {
    local importer_pkg=$1 importer_apk=$2 importer_label=$3
    fresh upgraded
    settle
    if has text "Not now"; then
        tap text "Not now"
        wait_for text "Calm phone (optional)"
    fi
    if has text "Calm phone (optional)"; then scroll_to text Done; tap text Done; fi
    wait_for text Texts
    open_settings
    scroll_to text "Export settings"
    begin_export
    tap text "Export settings"
    step exported
    record_export
    remove_owned "$PKG"
    PKG=$importer_pkg APK=$importer_apk LABEL=$importer_label
    fresh returning
    open_settings
    step importer-before
    scroll_to text "Import settings"
    tap text "Import settings"
    # Both launchers request confirmation before opening Android's picker.
    wait_for text "Overwrite your current settings?"
    step confirm
    tap text Confirm
    wait_for text parem_settings.json
    step document-picker
    tap text parem_settings.json
    wait_foreground "$PKG"
    settle
    step imported
    home
    # Both importers must actually restore a label from the upgraded fixture.
    # Identically ignored files would otherwise yield identical preferences.
    wait_for text Texts
    step importer-home
    remove_export
}

scenario_transfer-self() { transfer "$SELF_PKG" "$SELF_APK" "$SELF_LABEL"; }

scenario_transfer-cross() {
    [ -n "$PEER_PKG" ] || { log "transfer-cross needs --peer-apk, --peer-pkg and --peer-label"; return 1; }
    transfer "$PEER_PKG" "$PEER_APK" "$PEER_LABEL"
}

scenario_wellbeing() {
    fresh returning
    sh_ appops set "$PKG" GET_USAGE_STATS allow
    drawer_menu Clock
    tap desc "Time limit, No limit"
    wait_for text "Select daily time limit"
    step limit-sheet
    tap text 15m
    step limit-set
    drawer_menu Clock
    step menu-with-limit
    tap text "Mindful pause"
    step pause-on
    open_drawer
    scroll_to text Clock
    tap text Clock
    wait_for text "Why are you opening Clock?"
    step pause-question
    wait_for text "Open Clock"
    step pause-ready
    tap text "Open Clock"
    wait_away
    step pause-opened
    home
    long_press_background
    tap text "Focus for 25 min"
    settle
    step focus-on
    open_drawer
    search Settings
    settle
    if has desc "Search apps…" && has app Settings; then tap app Settings; fi
    step focus-blocks-launch
    home
    open_settings
    scroll_to desc "Focus mode"
    step settings-focus-row
    tap desc "Focus mode"
    step focus-sheet
}

# Each screen, then Back from it and Home from it.
open_screen() {
    case "$1" in
        drawer) open_drawer ;;
        drawer-query) open_drawer; search Ca ;;
        settings) open_settings ;;
        home-menu) long_press_background; wait_for text "Focus for 25 min" ;;
        app-menu) drawer_menu Clock ;;
        slot-menu) long_press any "Long press to select app"; wait_for text "Select app" ;;
        picker) long_press any "Long press to select app"; tap text "Select app"; wait_for desc "Search apps…" ;;
        hidden-apps)
            open_settings
            scroll_to desc "Hidden apps"
            tap desc "Hidden apps"
            if [ -n "${HIDDEN_LABEL:-}" ]; then wait_for app "$HIDDEN_LABEL"
            else settle; fi ;;
        theme-sheet) open_settings; scroll_to desc "Theme mode"; tap desc "Theme mode" ;;
    esac
}
SCREENS=(drawer drawer-query settings home-menu app-menu slot-menu picker hidden-apps theme-sheet)

# Pressing Home on the reference Home menu can leave the sheet open. Preserve
# that checkpoint, then dismiss any surviving sheet before the next gesture.
reset_navigation() {
    home
    if ! has any "Long press to select app"; then
        key BACK
        settle
        home
        wait_for any "Long press to select app"
    fi
}

scenario_back-home() {
    # A nonempty hidden list is a separate page. The rotation test uses the
    # empty state, which stays in Settings after the same row is tapped.
    local s HIDDEN_LABEL=YouTube
    fresh returning-hidden
    for s in "${SCREENS[@]}"; do
        open_screen "$s"
        step "$s"
        key BACK
        step "$s-back"
        reset_navigation
        open_screen "$s"
        key HOME
        settle
        step "$s-home"
        reset_navigation
    done
}

rotate() {
    local end=$((SECONDS + TIMEOUT_S))
    sh_ settings put system user_rotation "$1"
    while :; do
        dump
        [ "$(rotation)" = "$1" ] && return 0
        [ $SECONDS -ge $end ] && { die "rotation did not reach $1"; return 1; }
        sleep 0.3
    done
}

scenario_rotation() {
    local s w h short HIDDEN_LABEL=
    read -r w h <<< "$(screen_size)"
    short=$((w < h ? w : h))
    if (( short * 160 < DENSITY * 600 )); then
        # Both launchers request portrait on a phone. Record that behavior
        # separately before a fresh tablet launch at a 720 dp short edge.
        fresh returning
        wait_for any "Long press to select app"
        sh_ settings put system user_rotation 1
        step phone-landscape-request
        [ "$(rotation)" = 0 ] || die "phone portrait lock was not applied"
        rotate 0
        remove_owned "$PKG"
        use_tablet_density "$((short * 160 / 720))"
    fi
    fresh returning
    wait_for any "Long press to select app"
    rotate 1
    step home-landscape
    rotate 0
    for s in "${SCREENS[@]}"; do
        open_screen "$s"
        rotate 1
        step "$s-landscape"
        rotate 0
        step "$s-portrait"
        home
    done
}

# A foreground change precedes Android saving the activity. Killing a pausing
# launcher discards its task and Back may open an unrelated previous Home.
saved_background_task() {
    awk -v activity="$PKG/$ACTIVITY" '
        /Hist +#[0-9]+:/ { own = index($0, activity " ") != 0; saved = stopped = 0 }
        own && /mHaveState=true/ { saved = 1 }
        own && /state=STOPPED/ { stopped = 1 }
        own && saved && stopped { found = 1 }
        END { exit !found }'
}

# Android kills a background process and brings it back later. For a debuggable
# app run-as can kill it as its own user while another app is in front.
kill_in_background() {
    local original end
    original=$(sh_ pidof "$PKG")
    [[ "$original" =~ ^[0-9]+$ ]] || die "expected a single foreground process"
    sh_ am start -W -n com.android.settings/.Settings > /dev/null
    wait_foreground com.android.settings
    end=$((SECONDS + TIMEOUT_S))
    until sh_ dumpsys activity activities | saved_background_task; do
        [ $SECONDS -ge $end ] && { die "launcher did not save its background activity"; return 1; }
        sleep 0.3
    done
    [ "$(sh_ pidof "$PKG")" = "$original" ] || { die "process changed before kill"; return 1; }
    sh_ am kill "$PKG"
    end=$((SECONDS + TIMEOUT_S))
    # A default Home can be restarted immediately. Never kill its replacement.
    if [ "$(sh_ pidof "$PKG")" = "$original" ]; then
        sh_ run-as "$PKG" kill -9 "$original" 2> /dev/null || true
    fi
    while [ "$(sh_ pidof "$PKG")" = "$original" ]; do
        [ $SECONDS -ge $end ] && { die "process did not die"; return 1; }
        sleep 0.3
    done
    key BACK
    wait_foreground "$PKG"
}

scenario_process-death() {
    fresh returning
    open_settings
    scroll_to desc "Theme mode"
    step settings-scrolled
    kill_in_background
    step settings-restored
    home
    open_drawer
    search Ca
    step drawer-query
    kill_in_background
    step drawer-restored
    home
    long_press_background
    wait_for text "Focus for 25 min"
    step home-menu
    kill_in_background
    step home-menu-restored
    home
    step home
}

# Exercise the exact same rows even when a build exposes a container in
# place of a Switch. The comparator separately reports the role and state.
# Sort by usage requires a grant, which is absent on a clean install.
TOGGLES=(
    "Lock home layout" "Show icons" "Auto show keyboard" "Contact search"
    "Search history" "Open single match automatically" "Daily new wallpaper"
    "Dim wallpaper" "Status bar" "Crash reports"
)

scenario_settings-toggles() {
    fresh returning
    open_settings
    local row
    for row in "${TOGGLES[@]}"; do
        scroll_to any "$row"
        tap_setting "$row"
        step "toggle-$(slug "$row")"
        back_to_settings
        scroll_to any "$row"
        tap_setting "$row"
        step "toggle-back-$(slug "$row")"
        back_to_settings
    done
}
