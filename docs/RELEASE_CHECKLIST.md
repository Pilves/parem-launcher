# Release checklist

The device pass Patric runs before tagging `v*`. Agents prepare the release;
nobody tags until every box below is ticked on a real device. Copy this file's
checklists into the release PR or issue and tick them there — don't edit this
file to record a pass.

A failure becomes a roadmap row (`M<n>-WP<k>`, one per finding) and blocks the
tag until it is fixed and the affected section is re-run.

Run the following checks on the candidate commit before the device pass.

- **Unit tests** and **Rust launcher** test and build both editions and the
  generated adapters. **Smoke tests** runs the Android UI smoke test and a
  direct debug upgrade from v6.3.1. On Android 14 the upgrade must retire
  the old WorkManager job while keeping the theme schedule, Home slot and
  app UID. Smoke tests does not run on a tag push, so start it by hand on
  the candidate commit.
- **Rust release smoke** installs test-signed release APKs, makes each one
  Home, checks onboarding, the drawer and calculator, schedules wallpaper,
  and exports and imports a setting.
- **Debug APK** on a manual run produces `play-check` with `full.apk` and
  `play.aab`. Both files use disposable keys. They cannot update a production
  install. Keep them separate from a bundle intended for Play Console.
- **Reproducible build** with an empty tag builds the selected Full APK in
  two fresh checkouts. After release, supply the tag to compare the
  published APK as well.

On the Rust candidate also check a 320 × 640 dp display at Large text, an Android transfer with legacy
text size, and a backup round trip with each preference type and excluded
device keys. Complete the physical restore and upgrade tests below.

## Direct update from v6.3.1

- [ ] Use a spare device. Record the original package, version, signing
      certificate and distribution channel. Install the matching update
      without clearing data. Use the same certificate for both APKs.
- [ ] Before the update, complete setup, make Parem Home, pin apps, bind a
      widget, rename an app, choose a theme schedule and start timed Focus.
      Record the settings, slot order, widget and remaining time.
- [ ] After the update, press Home. Check that setup stays complete, the
      same apps and widget open, and the Focus countdown continues. Confirm
      that a blocked app stays blocked.
- [ ] Check the current jobs with `adb shell dumpsys jobscheduler`. A
      registered Parem job must target `com.parem.launcher.rust.Jobs`.
      Check the registered jobs section separately from historical entries.
      On Android 14 and later check the `androidx.work.systemjobscheduler`
      namespace too. No Parem `SystemJobService` job should remain after
      the first Home resume. Reboot and confirm each enabled schedule.
- [ ] Check that website shortcuts and web searches leave the daily app
      open counts unchanged. Direct app launches still increment them.
      Verify the optional crash report choices and the disclosure about
      reports saved before the update.

## Setup

- [ ] Release-candidate APK installed over the previous release (not a fresh
      install), so prefs migration is exercised
- [ ] Parem is the default launcher; accessibility service enabled
- [ ] At least one folder, two widgets and one app limit already configured
- [ ] Phone in portrait; tablet (or a large-screen device) at hand for the
      landscape sections

## Core — every release

### 1. Home gestures

- [ ] Swipe down runs its configured action
- [ ] Swipe left / right launch their apps; disabled ones do nothing
- [ ] Hold empty Home and check haptic feedback and just Widgets, Focus
      for 25 min and Settings. During Focus check the remaining time and
      the countdown before ending a session.
- [ ] Draw each mapped gesture letter — the right app launches; a fast letter
      does not also fire a swipe
- [ ] Flashlight action toggles the torch, and stays in sync after toggling it
      from quick settings

### 2. Double-tap lock (trap #1)

- [ ] Double tap locks the screen (Android 9+, accessibility service on)
- [ ] Service off, device admin on: double tap locks, next unlock asks for PIN (fingerprint refused)
- [ ] Settings › Gestures "turn off" row deactivates the admin; uninstall then needs no extra step
- [ ] With the admin active, uninstall is blocked until it is turned off, and the system screen says why
- [ ] Service off, admin off: first explanation offers the admin option, later taps toast and point to Settings › Gestures
- [ ] Other double-tap actions (app, none) do what they say

### 3. Slots, menus, folders

- [ ] Tap each filled slot — the app launches
- [ ] Tap Add shortcut for an app, website or folder. Hold a shortcut to
      rename or edit, replace or remove. Check Undo and the layout lock.
- [ ] Hold the app in the drawer to set or clear a limit under Calm.
      Check Manage app separately and verify work and private restrictions.
- [ ] Open a folder, launch from it, edit it, delete it
- [ ] A slot with an exhausted app limit shows the limit warning, not the app

### 4. Clock, date, screen time

- [ ] Tap clock → clock app; long press → pick a different clock app
- [ ] Tap date → calendar app; long press → pick a different calendar app
- [ ] Tap the screen-time row → screen-time view; numbers look plausible
- [ ] Weather shows, dims when stale (3–24 h), hides past 24 h

### 5. Widgets — portrait and landscape

- [ ] Open Widgets and check that the empty page shows just Add widget,
      and that a sideways swipe starting on it returns Home without opening
      the picker. Add here; the button stays under the widget until there are six in
      total. Hold the page background and choose Add widget; holding the widget shows only its own options. Fill
      the page and check the strip at its end still opens the page menu. Then tick Add to Home instead and add again. Binding and configuration
      return to the chosen destination. Check Move from Home at six on Home.
- [ ] Cancel removal of a widget and verify its data survives. Then confirm
      removal and verify a slot becomes available.
- [ ] Move a configured widget in both directions. Check that its configuration
      and height survive. Reorder widgets on one page and check the other.
- [ ] Assign Widget space to either horizontal swipe. Scroll a long stack, choose
      Resize widgets, resize its last widget and return to Home with Back or a swipe on the background.
- [ ] On a light theme, give a white clock a dark widget background. Confirm
      it survives a move and restart, then swap providers and check it resets.
- [ ] With two widgets, swipe sideways, up and down from each bar, in Widget space
      and on Home. The page moves and no widget changes height.
- [ ] Choose Resize widgets in Widget space, hold a bar, drag it onto another widget and restart.
      Verify the new order. Repeat with the menu and animations off. Check
      numbered handles and Widget height with TalkBack and a keyboard.
- [ ] Widen Widget space to 840dp with three widgets. Check the two columns,
      the last widget’s width and the order after returning to portrait.
- [ ] On Android 15 or later check the widget picker before and after granting
      persistent binding access. Check a provider with only a generated preview.
- [ ] Drag a widget taller and shorter with shortcuts above and below it.
      Check the live preview while holding the handle. Shortcuts move as
      each row fits or stops fitting. Releasing keeps that layout and shows
      the usual notice for hidden apps. A cancelled drag restores the size.
- [ ] Open Parem from its app icon and press Home. Resize a digital clock
      that adjusts its text to fit. Hold the handle still and check that
      the text adjusts before release. Cancel and check the original size.
- [ ] Resize both widgets in a stack. Keep the handle visible when the
      stack scrolls, then reorder the widgets and remove one.
- [ ] Rotate: widgets survive, landscape widgets start just below the clock
- [ ] Reboot or force-stop: widgets come back (no blank boxes)
- [ ] Home apps that don't fit beside widgets are never silently hidden

### 6. Capacity-capped apps picker

- [ ] Adjust the shortcut count from zero to the displayed maximum.
      Back keeps the saved count. Check that the maximum reflects widgets.
- [ ] Remove a widget — a previously rejected count becomes selectable

### 7. Settings walk

- [ ] Walk every Settings branch. Each level has one to three choices.
      Search for a switch, check it stays unchanged and return to the query.
      Open a duration picker and cancel. Check the original value remains.
- [ ] Theme switch / scheduled theme applies without a restart loop
- [ ] Back returns one level at a time and eventually Home. Home button from any sub-screen resets
      to home

### 8. Export / import

- [ ] Export settings to a file
- [ ] Change slots, gestures and an app limit; import the file
- [ ] Everything restores, including app limits — enforced immediately,
      without reopening settings

### 9. Contact search

- [ ] Toggle on → permission prompt; grant → a typed contact name shows a
      call row below the apps
- [ ] Toggle on, deny → toggle stays off, no contact rows, no re-prompt
- [ ] Revoke Contacts in system settings → toggle shows off on next visit
- [ ] Toggle off → no contact rows; no other screen ever asks for Contacts

### 10. Tablet landscape

- [ ] Widgets sit in the right-hand column, apps on the left
- [ ] Gesture letters work in landscape
- [ ] Rotating back to portrait restores the stacked layout

### 11. Sheet scrolling

- [ ] Tall sheets (screen time, app limits, focus mode, folder creation) open
      fully expanded and scroll on a short/landscape screen
- [ ] Long-press menus in the drawer and on slots reach their last row

## Performance

CI has no performance gate since the Kotlin app left the tree. Run
`scripts/perf-budget.mjs` by hand on an installed build; it compares against
`scripts/perf-baseline.json`. The [Rust measurement guide](../rust-launcher/tests/performance.md)
covers paired release comparisons.

Do not change `scripts/perf-baseline.json` to make a failing run pass. A
change to the pinned reference or the regression thresholds needs explicit
evidence and review.

Budgets are checked on a device, release build:

- [ ] Mid-range phone, release APK installed and set up as home, USB
      debugging on: `node scripts/perf-budget.mjs --package com.parem.launcher`
      — cold start < 300 ms, return home < 100 ms, < 1% janky frames, no
      frame > 32 ms. Ignore its REGRESSION lines (the baseline is a Kotlin
      debug build on the CI emulator); record the numbers in the release PR

Device numbers (owner's pass; the script's `--out` JSON has the same keys).
Measure the non-debuggable Rust release build. Keep the two channels and the
isolated tablet results separate.

| metric | tablet (release, `adb` over Tailscale) | phone (release) | budget |
|---|---|---|---|
| cold start | _ ms | _ ms | < 300 ms |
| return home from Settings | _ ms | _ ms | < 100 ms |
| drawer scroll, janky frames | _ % | _ % | < 1% |
| drawer scroll, worst frame | _ ms | _ ms | ≤ 32 ms |
| omnibox typing, janky frames | _ % | _ % | < 1% |
| omnibox typing, worst frame | _ ms | _ ms | ≤ 32 ms |
| release APK on disk | _ MB | — | no budget set |

The same numbers by hand, when the script cannot run (e.g. a build that is
not past onboarding). `P=com.parem.launcher`; the release APK is the one
under test, with Parem set as home and the screen unlocked:

```
P=com.parem.launcher
# If using wireless debugging, use the IP and connection port shown on the device.
adb connect "$TABLET_IP:$WIRELESS_DEBUGGING_PORT"
adb shell cmd package set-home-activity $P/com.parem.launcher.MainActivity
# cold start: repeat 10x, take the median TotalTime
adb shell am force-stop $P
adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.HOME -n $P/com.parem.launcher.MainActivity
# return home: open Settings, then press home; TotalTime of the second line
adb shell am start -W -a android.settings.SETTINGS
adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.HOME
# frames: reset, do the gesture (swipe the drawer up/down ~10 times, or type
# a few letters in the omnibox), then read the summary
adb shell dumpsys gfxinfo $P reset
adb shell dumpsys gfxinfo $P | sed -n '/Janky frames/p;/90th/p;/99th/p'
adb shell dumpsys gfxinfo $P framestats | awk -F, 'NR>1 && $1==0 {print ($14-$2)/1e6}' | sort -n | tail -1   # worst frame ms
```

## Battery soak (24 h)

Expected background work for the Rust build

- Parem requests no wake lock permission and starts no foreground service.
  Android runs persisted JobScheduler work for the theme (ID 2, every
  three hours when battery allows), wallpaper (ID 1, every eight hours
  with network and sufficient battery) and a one-shot Focus end when
  grayscale needs to be restored (ID 3).
- A visible Home date line can refresh enabled weather. Successful readings
  are cached for an hour. Failures set a ten-minute retry delay. Focus schedules
  are checked on use instead of polling their boundaries.
- The quiet listener is disabled until enabled by the user. It checks
  the notification before looking up apps that might need filtering.
- Per-app grayscale checks run while the screen is interactive and a
  marked-app watch is needed. Screen off cancels the timer. Home removes
  the screen receiver and any pending check.
- The Home clock listens for time and date changes while Home is resumed.
  Battery updates are requested only when the percentage is visible.
  Minute ticks do not rescan usage events.

Setup: release APK, Parem default home, and every background feature on —
weather, scheduled or sunrise theme, daily wallpaper, a focus schedule with
"grayscale during focus", quiet notifications, one grayscale-marked app, one
app limit. Charge to full. Physically unplug the phone for the whole run and
use wireless adb. `adb shell dumpsys battery unplug` only simulates battery
state; it does not disconnect charging and cannot substitute for an unplugged
power-use measurement.

- [ ] `adb shell dumpsys batterystats --reset`, then 24 h of ordinary use
      including: 30 min in the grayscale-marked app, a focus window that ends
      while another app is in front, and a night with the screen off
- [ ] `adb shell dumpsys batterystats --charged com.parem.launcher > soak.txt`
      (find Parem's uid with `adb shell dumpsys package com.parem.launcher | grep userId`)
- [ ] Estimated power use: Parem's uid line (mAh) ÷ the `Capacity` figure
      < 1% for the day
- [ ] Parem's job wake locks target `rust.Jobs` and total less than a minute.
      There are no alarm wakeups or foreground-service time.
- [ ] `adb shell dumpsys alarm | grep com.parem` prints nothing;
      `adb shell dumpsys power | grep -i parem` shows no held wake lock;
      `adb shell dumpsys jobscheduler | grep -A3 com.parem.launcher` lists only
      the enabled theme, wallpaper and Focus-end jobs
- [ ] Grayscale tick cost: `--reset`, 30 min screen-on in the marked app, then
      30 min in the same app unmarked; Parem's CPU delta between the two runs
      is under 1% of device CPU
- [ ] Record the numbers in the release PR

## This release touched

Rewrite this section for each release from `[Unreleased]` in CHANGELOG.md and
the roadmap rows that landed: one line per change, saying what to try on the
device. Delete it again once the tag is pushed.

7.2.0, the checks that only a phone can settle, most important first:

- [ ] Fresh install as the home app: a swipe up that starts on "Swipe up from the middle for apps" opens the app list. A tap on the tip does too.
- [ ] Home on a pale and on a dark wallpaper, with both themes: text follows a clearly light or dark picture, and the theme on a mixed one. Change the wallpaper while Home is showing and again from Android settings: the colour follows.
- [ ] Open Parem from App info › Open, add a shortcut, change the theme and start Focus, then press Home: all of it shows at once.
- [ ] Hold a notification, set Quiet notifications › Rules › Bring back to two minutes from now (Android 11 or later): Home shows "Held notifications: 1", the item returns to the shade at that time and is not hidden again.
- [ ] Two widgets in Widget space: swipes that start on either bar change page and resize nothing. Resize widgets turns dragging on; Back, or a tap on a widget, ends it without leaving the page.
- [ ] Quiet notifications: let a chat app post two messages, then allow the app. Both come back. Repeat with Turn off filter.
- [ ] Focus on: 112 offers to call, and Enter opens the dialer with the number filled in. Do not call.
- [ ] Full Home with Quiet notifications on: no shortcut disappears or moves when a notification is held.
- [ ] Widget space with three widgets, one of them a long list: the list scrolls to its end, then the page scrolls. Add widget shows under the last one.
- [ ] Swipes that start on the clock, date and screen time act like swipes from the background; taps and holds still open their own things. A double tap beside the date runs the double-tap action.
- [ ] Hold an app › Calm › Mindful pause works without usage access.
- [ ] No allowed apps, Focus for 25 min: the message says only calls work and how to end it, and fits at 200% font.
- [ ] Type ma, ps, (18+6)/3, 1,200/3 and 6×7 in search. Nothing opens by itself while typing a sum.
- [ ] A video app left open across midnight: the total on Home the next morning is not doubled.
- [ ] Weather city search in the phone's own language. With the phone in English (United States) the temperature shows °F.
- [ ] Daily new wallpaper on, change the theme: the matching photo arrives within minutes.
- [ ] Make Parem your home screen, cancelled twice with Don't ask again: the third tap opens Android's Home app settings.
- [ ] Uninstall an app from the app list: its Home shortcut goes too. Update an app and pause the work profile: their shortcuts stay.
- [ ] TalkBack on a calendar or music widget: the buttons inside it can be found and used.

## UX device checks from 6.0

These checks came from the 6.0 UX packages, one subsection per package. Run
with TalkBack on unless a line says otherwise.

### UX-2 — TalkBack users can leave home (M4-WP32)

- [ ] **Merge gate (trap #1):** TalkBack on, first swipe right on home lands on
      the clock or a slot — never on "lock layout description…"; linear
      navigation never reaches it at all
- [ ] TalkBack on: the "All apps" row shows under the slots (portrait and
      landscape) and opens the drawer; turning TalkBack off from the volume-key
      shortcut while home is showing hides it again
- [ ] TalkBack actions menu on a slot lists All apps, Settings, Notifications,
      Add widget, Open widget space and the configured swipe apps; each one does what it says
- [ ] Screen time reads "Screen time today, 1 minute" (not "1 m"); the settings
      info icon reads "App info"; a work-profile app's dot reads "Work profile"
- [ ] With the "All apps" row showing, no slot is cut off at the bottom

### UX-3 — Touch is steady and consistent (M4-WP44)

- [ ] On the Tab S8 and a phone: a 1-second press with about 5dp of drift on a
      slot launches the app (no swipe, no menu until the long-press delay)
- [ ] Long-press on a slot, on empty home, on a drawer row, on the clock and on
      the date vibrates with system touch feedback on, and stays silent with it
      off
- [ ] Gesture letters: a recognised letter buzzes once and launches; a stroke
      that turns but matches nothing (or a letter with no app) buzzes REJECT and
      its trail fades out; with "Remove animations" on it clears instantly
- [ ] With the home layout locked, long-press on a slot buzzes REJECT and shows
      locked-layout feedback with an Unlock action
- [ ] Pressed labels dim on touch-down and are never left dimmed after a swipe
      or a letter stroke; swipes fire at the same finger travel on phone and
      tablet

### UX-5 — Accessibility semantics (M4-WP35)

- [ ] TalkBack walk of Settings reads each row once as "label, role, state"
      ("Auto show keyboard, switch, off"; "Theme mode, Dark"); no orphan "Off" nodes
- [ ] Heading navigation jumps between the settings sections and the
      sheet titles
- [ ] App limits: each row names its app, usage today and limit; picking a
      limit updates what the row says
- [ ] Mindful pause: "Open X" is spoken exactly once, when the countdown ends
- [ ] Focus allowed apps: ticking a 6th app is announced and stays unticked
- [ ] Drawer: the search field reads "Search apps"; a no-match query announces
      "No apps found"
- [ ] At 200% font, settings rows, sheet rows and the limit rows still fit
      their text with no clipping (rows grow past 48dp)

### UX-8 — Locale-correct copy (M4-WP48)

- [ ] The focus-blocked toast fits 2 lines at 200% font on the Tab S8.

### Polish (M4-WP30)

- [ ] The focus-schedule and theme-schedule time pickers follow the app's light or dark theme and accent.
- [ ] The app-count picker's numbers don't collide with its label, including at 200% font.
- [ ] Editing a folder keeps its name, apps and websites; a hidden app in it survives Save.

## Never checked on a device

Collected on 2026-12-09 from the "not verified" lines of closed work packages
and from the per-release rows of 6.0 to 6.3.
Nothing in the repo records that any of these was ever run. Tick one off by
running it and deleting the line; a failure becomes a roadmap row.

From the second lean round of 2026-12-09 (layouts and sheets rebuilt on shared code):

- [ ] Settings screen at Default and at the largest text size: every row's spacing matches 6.3.0, and TalkBack reads each row as one item.
- [ ] Weather sheet: it opens as a rounded sheet with a drag handle, the keyboard pushes the result list up without covering it, and picking a place updates the Weather row. Repeat in landscape with the keyboard open: the search field stays visible and the results can be reached. Rotating with the sheet open closes it cleanly.
- [ ] Home slots in portrait and landscape: a long app name wraps to two lines and ends in an ellipsis; a tap, a long press and d-pad focus each work on a slot.
- [ ] Folders and gesture-letter mappings made on 6.3.0 still load after the update.
- [ ] Focus sheet: change the allowed apps, save, reopen: same apps in the same order. Closing the sheet refreshes the Focus row.
- [ ] App list tip line: tap it on a sum (copies), a contact (dials), a quick action and a setting.
- [ ] New folder sheet: pick apps, accept, save: the folder holds them in the order tapped.

From the fixes of 2026-12-09:

- [ ] Tap a mapped letter and test changing or clearing its app. All other mappings survive.
- [ ] With a widget added, switch widget placement between above and below the apps a few times: the widget still draws and takes touches.
- [ ] Tap the home clock and the date with a mindful pause or a limit set on the clock or calendar app: the sheet shows that app's own name.

**Settings and lifecycle**
- [ ] Rotate with Settings open, once on the main list and once with a picker sheet open: no crash, and Parem stays the default home.
- [ ] With the theme on "System", flip the system dark mode: Parem recreates in the new colours, with daily wallpaper on and off.
- [ ] Press Home and reopen quickly while the lock consent sheet is open: the sheet closes with its screen.
- [ ] Predictive back peeks from the drawer and from Settings on Android 14+; insets are right on API 29 and with 3-button navigation.

**Widgets**
- [ ] Kill Parem while the system's widget bind or configure dialog is open: the widget ends added or cleanly removed.
- [ ] Configure a work-profile widget, and cancel a widget's configuration: existing widgets are untouched.
- [ ] Uninstall a widget's provider, including with the profile off or in safe mode: the placeholder offers Swap and Remove.
- [ ] On API 29 or 30, add a widget that adapts to its size (a clock) and resize it: it redraws for the new size.

**Quiet notifications**
- [ ] Snoozed notifications survive a reboot; note whether the end of a hold or a release alerts audibly.
- [ ] On Android 11 or later, set Quiet notifications › Rules › Bring back to two minutes from now with an item held: it returns to the shade at that time and stays there. A new message in the same conversation is held again.
- [ ] Home shows "Held notifications: 1" within a minute of a notification being held, opens the quiet list on tap, and drops the line after Dismiss all.
- [ ] Install v6.0.2, let Quiet hide a notification, then update to this build: the notification is still in the quiet list.
- [ ] A quiet-list item for an app with mindful pause still opens after the pause.
- [ ] Play Protect accepts a sideloaded Full build with notification access on.

**Grayscale and lock**
- [ ] The grayscale grant survives a reboot and a system update; on Xiaomi, check the extra "USB debugging (Security settings)" switch.
- [ ] After the grant is revoked, the grayscale quick action explains it and does nothing else.
- [ ] With Advanced Protection on, the accessibility lock is revoked and the device-admin lock still works.
- [ ] Sideload on Android 13+ with restricted settings. Skip optional setup, choose a lock gesture and check the accessibility and device-admin choices. Verify the admin can be removed under Settings › Gestures.
- [ ] During Focus, tapping the clock, the date or the screen-time line is gated like any other launch.
- [ ] Private Space on API 36 with "hide when locked": nothing shows in the drawer or in search while locked.
- [ ] Private Space on API 35: lock it from the app list. The row goes, a message says to search for "Private", and that search finds and unlocks it. While it is open, the row is in the list.
- [ ] "alarm 7:30" and "timer 10m" on a phone with an OEM clock app: the alarm or timer is set without opening the app's own screen.
- [ ] A pinned site with an installed web app opens the web app, not the browser.
- [ ] Uninstall from the drawer menu: the list reloads without the app.

**Screens and devices**
- [ ] On a real foldable folded and unfolded, in split screen and in a desktop window: home, drawer, Settings and one sheet show without clipped or stretched content.
- [ ] Any e-ink device: no animations, readable pressed states.
- [ ] On a phone with no daily photo yet, turn daily wallpaper on with only the photo list blocked, so the fallback image is used: the lock screen shows that image, not a blank one.
- [ ] On an OEM ROM (Samsung, Xiaomi), dismiss the default-home prompt once, then tap "Set as default launcher" again: the system prompt or its settings screen opens.

## Phone pass — both flavours

These checks originated in the 6.0.0 final phone pass; adapt them to the current
release and record any unavailable checks. Record the commit, APK SHA-256, flavour, version, device model and Android version,
then record pass/fail, observed result and a screenshot or notes for every item.
Run the steps once with `play` and once with `full`, on a physical phone. Debug
APKs are for this early pass only; repeat on signed release builds before
release. The tag workflow produces the signed Full APK and a Play AAB, not an
installable Play APK; obtain an installable Play build signed for the intended
test route and record its provenance and certificate. Flavours have the same application ID: export settings and use a
spare test device before uninstalling or replacing an incompatible signature.
Do not clear the daily phone's data or change its wallpaper for this test.

- [ ] Fresh install, make Parem the default home app, complete or skip onboarding,
      and return home. Swipe up repeatedly at different speeds, including after
      immediately returning from another app; verify the drawer opens and no
      long-press menu appears. Long-press home deliberately and verify its menu.
- [ ] Add apps and a folder; edit its name and contents, launch its members,
      remove a slot and use Undo. Repeat with a hidden app in the folder.
- [ ] Grant usage access, notification access, contact access and the optional
      lock accessibility service from their in-app routes. Read each disclosure;
      decline first, retry and agree, then revoke in Android Settings and verify
      the corresponding feature reports the missing access and can be restored.
- [ ] Deny contacts until Android stops offering the permission prompt; verify
      the app explains how to restore it in Android app settings, then grant it
      there and verify contact search works. Reset permission state on the test
      device afterwards.
- [ ] Test grayscale's computer grant using the app's instructions. Verify the
      Play build offers the computer route and no in-app wireless pairing; verify
      Full offers its pairing route and that cancelling it leaves colour intact.
      Test the grant, enabling grayscale and restoring colour on each flavour.
- [ ] Run the USB grant from the website on a computer. Verify the phone asks
      to allow the computer each time, and that the page needs its USB
      permission again on the next visit.
- [ ] Full: turn wireless debugging off and on, then pair in Parem with a fresh
      code; verify the grant succeeds even if a stale local mDNS entry remains.
- [ ] Open home, app, folder, limit, focus, widget and lock/consent sheets;
      reach the last action, dismiss by Back and outside tap, and verify their
      intended action. Repeat at Android font size 200% with keyboard open.
- [ ] Select a right-to-left system language, restart Parem and verify home
      alignment, drawer, folder and sheets are readable and Left/Right choices
      match their visible direction; repeat key sheets at 200% font.
- [ ] On a spare device and test account, configure distinctive home slots,
      folder, weather place and settings. Allow Android cloud backup to complete,
      restore to a clean installation on another test device, and verify Parem's
      preferences and weather place did not return from cloud backup. Record the
      Android version and backup/restore route; a fresh install alone does not
      prove exclusion. Never inspect another person's backup.
- [ ] Separately use Android 12+ device-to-device transfer between test devices
      with distinctive settings and a folder. Verify the preferences transfer,
      identify anything missing, and verify weather and optional access state;
      permissions must be re-granted when Android requires it. Cloud and device
      transfer are different paths and must not substitute for one another.
- [ ] Check weather requests only after opt-in and turning it off clears
      saved temperature as described in the weather sheet.

Record failures and device-specific behaviour without marking this gate complete
until both release flavours have passed. Cloud backup and transfer need suitable
spare devices and accounts; if unavailable, leave those boxes open.

**From the release rows of 6.0 to 6.3**

These were written for one release each and no result is on record.

- [ ] On a spare phone with the published, signed v5.5.1 full APK, configure home slots, a folder, a bound widget and a non-default theme; install this release's signed full APK over it without clearing data. Home opens and all four survive. No CI test covers this upgrade, and only a release-signed build can verify the key.
- [ ] Existing and newly added widgets render after resize, rotation and a process restart.
- [ ] Hidden-only searches offer the hint; locked Private Space never exposes a hidden-app hint; unlock refreshes the list
- [ ] App-limit and Focus gates work for home, folders, gestures, notification opens and web routes; test default browser, blocked default, and no default
- [ ] Midnight, timezone changes and Focus expiry refresh enforcement; deny/revoke usage, contacts, notification and accessibility permissions without a crash
- [ ] Schedule theme, wallpaper and Focus-end grayscale work. Restart the process and confirm Android runs each enabled job through `rust.Jobs`.
- [ ] With per-app grayscale active, turn the screen off, wake it, then switch between marked and unmarked apps. Verify each app's colour and that returning Home restores the expected colour.
- [ ] Full build: from a clean install, mark an app for grayscale and pair when asked. Verify the phone stays in colour outside that app and the notification says grayscale is set up. Then pair from the Grayscale row on another clean install and verify grayscale turns on
- [ ] Icons: with an icon pack and then with system icons, check that app list, home and screen-time icons are sharp; switch packs and turn icons off and on
- [ ] Profiles: with a work profile or Private Space, set a limit and a pause on an app present in both. The personal copy shows the limit warning; the other copy shows only the pause and no screen time on its row
- [ ] Import: start Focus, import a settings file with a different allowed list and verify the session keeps its own; import a file with a theme schedule and daily wallpaper and verify both start without reopening Settings
- [ ] Font (6.3): in Settings › Font pick each of Light, Regular, Condensed, Serif and Monospace. The clock, home apps, app list, settings, sheets and the screen-time graph all change at once; with Monospace at Larger text nothing on Home is cut off. On an install that had Bold font on before the update, the row shows Regular. Choose a font file and pick a TTF: every screen and sheet changes, including the screen-time graph and the titles and buttons of the theme-schedule time pickers, and home-screen widgets keep their own fonts. Choose a file that is not a font: it is refused with a message and the font does not change. With a font that has no Estonian or CJK glyphs, text in those scripts still shows, from the system font. Export settings with Custom chosen and import them on a device without the file: Parem shows Light

## Sign-off

- [ ] Every box above ticked on: device / Android version ___
- [ ] Tablet pass on: device / Android version ___
- [ ] CHANGELOG `[Unreleased]` renamed, fastlane changelog and
      `docs/releases/<tag>-notes.md` added, version bumped — then tag `v*`
      and push
