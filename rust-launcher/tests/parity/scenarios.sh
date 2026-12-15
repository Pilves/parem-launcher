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

HERE_PREFS="$HERE/prefs"

# step NAME: settle, then record hierarchy, screenshot, preferences, focus
# state and any new crash or ANR.
step() {
    local n base
    n=$(($(cat "$SCENARIO_DIR/.count" 2> /dev/null || echo 0) + 1))
    echo "$n" > "$SCENARIO_DIR/.count"
    base="$SCENARIO_DIR/$(printf %02d "$n")-$1"
    log "step $n $1"
    settle
    cp "$CUR" "$base.xml"
    A exec-out screencap -p > "$base.png"
    read_prefs > "$base.prefs.txt"
    {
        echo "foreground=$(foreground)"
        echo "ime=$(sh_ dumpsys input_method | awk -F= '/mInputShown=/ {print $2; exit}')"
        echo "time_ms=$(sh_ date +%s%3N)"
        echo "pkg=$PKG"
    } > "$base.meta.txt"
    incidents > "$WORK/incidents.now"
    comm -13 "$WORK/incidents.seen" "$WORK/incidents.now" > "$base.incidents.txt"
    cp "$WORK/incidents.now" "$WORK/incidents.seen"
    echo "$n-$1" > "$SCENARIO_DIR/.last"
}

# fresh [PREFS_FIXTURE|-] [home|nohome]: clean install, preferences written
# before first start, then the app in front.
fresh() {
    local prefs=${1:--} mode=${2:-home} i
    sh_ pm uninstall "$PKG" > /dev/null 2>&1 || true
    A install -t "$APK" > /dev/null
    for i in $(seq 1 50); do
        sh_ run-as "$PKG" true > /dev/null 2>&1 && break
        sleep 0.2
    done
    sh_ logcat -b all -c
    : > "$WORK/incidents.seen"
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
        settle
        swipe_screen 50 75 50 25
        TIMEOUT_S=6 wait_for desc "Search apps…" 2> /dev/null && return 0
    done
    wait_for desc "Search apps…"
}

# Tap the field first: whether it already has focus and a keyboard is up
# depends on settings and on how the screen was reached.
search() {
    if has desc "Clear query"; then tap desc "Clear query"; fi
    tap desc "Search apps…"
    type_text "$1"
}

open_settings() {
    long_press_background
    tap text Settings
    wait_for text Calm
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
    wait_for desc "Long press to select app"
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
    if has text Done; then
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
    wait_for text Agenda
    step drawer-renamed
    search Videos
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
    tap text "Time limit"
    step time-limit-no-usage-access
    key BACK
    home
    long_press desc "Long press to select app"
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

# The picker reached from a home slot: a single match is picked by itself in
# both apps, so wait for home and only tap the row if it is still listed.
pick_app() {
    search "$1"
    local end=$((SECONDS + TIMEOUT_S))
    while ! has desc "Long press to select app" && ! has text "$1" ; do
        [ $SECONDS -ge $end ] && break
        dump
    done
    if has desc "Search apps…"; then tap text "$1"; fi
}

scenario_home-slots() {
    fresh returning
    long_press desc "Long press to select app"
    tap text "Select app"
    wait_for desc "Search apps…"
    step picker
    pick_app Clock
    wait_for text Clock
    step slot1-clock
    long_press desc "Long press to select app"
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
    step slot1-removed
    tap text Undo
    step slot1-restored
    long_press text Settings
    tap text Rename
    wait_for text "Rename on home"
    type_text Setup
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
        case "$(foreground)" in "$PKG"/*) dump; grep -q 'text="Backup and about"' "$CUR" && return 0 ;; esac
        key BACK
        settle
    done
    case "$(foreground)" in "$PKG"/*) ;; *) die "did not return from row"; return 1 ;; esac
}

scenario_settings-rows() {
    fresh returning
    open_settings
    step settings-top
    local row
    for row in "${SETTINGS_ROWS[@]}"; do
        scroll_to any "$row" || { step "missing-$(slug "$row")"; continue; }
        step "row-$(slug "$row")"
        tap any "$row"
        step "opened-$(slug "$row")"
        back_to_settings
    done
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

# Export in this app, then import into a clean install of IMPORTER (this app
# or the peer). compare.mjs checks that the peer imports this app's file into
# the same stored preferences as this app does.
transfer() {
    local importer_pkg=$1 importer_apk=$2 importer_label=$3
    fresh upgraded
    if has text "Not now"; then tap text "Not now"; fi
    if has text Done; then scroll_to text Done; tap text Done; fi
    open_settings
    scroll_to desc "Export settings"
    tap desc "Export settings"
    step exported
    A exec-out cat /sdcard/Download/parem_settings.json > "$SCENARIO_DIR/export.json"
    [ -s "$SCENARIO_DIR/export.json" ] || die "no export file"
    sh_ pm uninstall "$PKG" > /dev/null
    PKG=$importer_pkg APK=$importer_apk LABEL=$importer_label
    fresh returning
    open_settings
    step importer-before
    scroll_to desc "Import settings"
    tap desc "Import settings"
    wait_for text parem_settings.json
    step document-picker
    tap text parem_settings.json
    wait_for text "Overwrite your current settings?"
    step confirm
    tap text Confirm
    settle
    step imported
    home
    step importer-home
    sh_ rm -f /sdcard/Download/parem_settings.json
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
    tap text "Time limit"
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
    if has text Settings; then tap text Settings; fi
    settle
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
        slot-menu) long_press desc "Long press to select app"; wait_for text "Select app" ;;
        picker) long_press desc "Long press to select app"; tap text "Select app"; wait_for desc "Search apps…" ;;
        hidden-apps) open_settings; scroll_to desc "Hidden apps"; tap desc "Hidden apps"; settle ;;
        theme-sheet) open_settings; scroll_to desc "Theme mode"; tap desc "Theme mode" ;;
    esac
}
SCREENS=(drawer drawer-query settings home-menu app-menu slot-menu picker hidden-apps theme-sheet)

scenario_back-home() {
    fresh returning
    local s
    for s in "${SCREENS[@]}"; do
        open_screen "$s"
        step "$s"
        key BACK
        step "$s-back"
        home
        open_screen "$s"
        key HOME
        settle
        step "$s-home"
        home
    done
}

rotate() { sh_ settings put system user_rotation "$1"; }

scenario_rotation() {
    fresh returning
    local s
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

# Android kills a background process and brings it back later. For a debuggable
# app run-as can kill it as its own user while another app is in front.
kill_in_background() {
    sh_ am start -W -n com.android.settings/.Settings > /dev/null
    wait_away
    sh_ am kill "$PKG"
    local end=$((SECONDS + TIMEOUT_S))
    while [ -n "$(sh_ pidof "$PKG")" ]; do
        sh_ "run-as $PKG sh -c 'kill -9 \$(pidof $PKG)'" 2> /dev/null || true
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

# The settings rows that are switches or check boxes, by description, in
# order. Taken from the app under test, so a row that lost its switch role
# shows as steps only one app reached.
settings_switches() {
    awk 'BEGIN { RS = "<node " } /class="android\.widget\.(Switch|CheckBox)"/ {
        if (match($0, / content-desc="[^"]*"/)) print substr($0, RSTART + 15, RLENGTH - 16) }' "$CUR"
}

scenario_settings-toggles() {
    fresh returning
    open_settings
    local row rows
    rows=$(settings_switches)
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        scroll_to desc "$row"
        tap desc "$row"
        step "toggle-$(slug "$row")"
        back_to_settings
        scroll_to desc "$row"
        tap desc "$row"
        step "toggle-back-$(slug "$row")"
        back_to_settings
    done <<< "$rows"
}
