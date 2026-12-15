# Launcher UI comparison

This is a black-box comparison of the Kotlin and Rust launchers on one
disposable Android emulator. It installs each APK fresh and drives the real UI.
The host builds `A11yDump.java` as a shell-only accessibility probe. Neither
launcher depends on it. Use the separate timing harness for performance.

## Run a comparison

Run from `rust-launcher/` on Linux with Bash, Docker, GNU coreutils, awk,
Node 22, `JAVA_HOME` pointing to a JDK and `ANDROID_HOME` containing platform 36
and build tools 36.0.0. Build both debug APKs first: the Kotlin one from a
checkout of `release/6.3` (`./gradlew :app:assemblePlayDebug`), the Rust one
here. Keep those files and the runner unchanged during capture.

Use an unlocked, offline Docker emulator with ADB inside the container,
`NetworkMode=none`, one English owner profile and no installed or retained data
for either test package. The runner requires an explicit emulator serial,
an emulator property and `PARITY_DISPOSABLE=1`. The usual pair is
`com.parem.launcher.debug` and `com.parem.launcher.rust`. The reference package
`com.parem.launcher.perfref` is also allowed. Supply only trusted debuggable
launchers. The Rust APK must have the standard network permission and native
code. Network traffic cannot leave the isolated emulator.

```bash
node --test tests/*.test.mjs tests/parity/*.test.mjs

container=parem-test-emulator
output=$(mktemp -d)
PARITY_DISPOSABLE=1 SERIAL=emulator-5554 tests/parity/run.sh \
  "$container" "$output" \
  ../../parem-6.3/app/build/outputs/apk/play/debug/app-play-debug.apk \
  target/apk/parem-rust-debug.apk \
  first-run drawer-search queries
```

Omit the scenario names to run the full list in `scenarios.sh`. Always run
`transfer-self transfer-cross` together. The fixtures expect the English app
labels and packages on the Google emulator image, including Clock, Settings,
Calendar, Camera, YouTube, a dialer and a browser. Missing system apps can stop a
scenario. The smaller `tests/android-smoke.mjs` check exercises the Rust APK
alone without assigning the Home role or granting permissions.

The optional `camera-actions` scenario is excluded from the default list. Add
its name to the command to check accessibility actions on an emulator with the
stock `com.android.camera2` app. It connects before opening the drawer, matches
the exact Camera label in the selected launcher, and invokes long-click and
click through the accessibility node. It checks for the app menu and the
camera activity. It grants no camera permission and never presses the shutter.
The advertised node actions and dispatch results are in `*.a11y.txt` alongside
the two screen captures.
Allow extra memory for this optional scenario. A 6,000 MiB Docker emulator was
killed by its memory limit during one Camera capture.

### Device and evidence safety

- Each side checks for existing installs and retained data, streams a fresh
  install with replacement disabled, and records the installed path and
  SHA-256. Cleanup requires both to match. Never run this on a personal device
  or a shared emulator. Do not interact with the UI during the test.
- Capture temporarily changes Home, animation scales, font scale, night mode
  and orientation. Rotation checks the phone portrait lock and uses a temporary
  density override on small displays to exercise tablet rotation. Wellbeing
  grants usage access to its disposable install. The scenario also opens Clock.
  Other paths open Android system screens, the document picker, dialer and
  browser. No call is placed. Process-death waits for Android to save and stop
  the launcher's activity before ending its background process.
- Use an empty Downloads directory. The transfer and settings-row scenarios
  refuse a pre-existing `Download/parem_settings.json` unless the operator
  explicitly supplies its exact `PARITY_PRESERVE_DOWNLOAD_SHA256`. That option
  moves the original to a unique sibling, checks the digest and restores it
  without overwriting another file. If restoration fails, the log identifies
  the preserved path. Inspect it before any further runs.
- The runner prints a private host directory under the selected output path.
  It contains screenshots, XML, preferences, focus and keyboard state, incident
  records, exported settings and the comparator used for the run. Keep these
  files out of version control. After an interrupted capture, verify cleanup
  before reusing the emulator. If cleanup fails, the runner attempts to leave
  `recovery.txt` with ownership evidence and original settings in the affected
  side's directory. Verify the device, path and digest before removing any
  leftover files. A forced stop can prevent exit traps from running.

## Interpret the results

Each scenario directory has a `result.txt`. A successful capture means the
actions reached their checkpoints. The separate strict comparison checks
foreground activities, keyboard visibility, accessibility order, roles, actions,
state, bounds, stored preference types and values, exports, crashes and ANRs.
Read `compare.mjs` for normalization rules and the eight-pixel bounds tolerance.
It compares the foreground identity on external screens. Screenshots are
available for inspection. No pixel similarity score is computed.

The allow-list is empty. Exit 0 requires a completed comparison with no
unapproved differences. Exit 1 requires review of differences or failed
scenarios. A safety refusal or failed cleanup stops the run. Never count
matching selector failures as a pass. To repeat only the comparison, set
`run` to the printed evidence directory and use its saved comparator.

```bash
node "$run/harness/compare.mjs" "$run/a" "$run/b" \
  --allow "$run/harness/allow-list.json"
```

## API 36 observations on 2026-12-15

The reference was the Play debug APK with Kotlin UI and the Rust core,
SHA-256 prefix `f215c91e7432`. Both sides used the same offline x86_64 emulator
with 16 KiB pages, a 1080 × 2400 display and 420 dpi. Each line identifies
the Rust debug APK by its SHA-256 prefix. These are separate paired runs during
development. A later APK has only the coverage shown for that APK. The image
also had a Camera test fixture alongside the stock Camera and Calendar apps.

| Scenario | Rust APK | Checkpoints per side | Strict differences | Observed behavior |
|---|---|---:|---:|---|
| first-run | `1e940ba652fc` | 6 | 272 | Home selection and optional setup completed. The first drawer opened without a keyboard in this Rust build. |
| upgraded | `1e940ba652fc` | 7 | 225 | Both opened Tools, found Agenda and Videos, and omitted the hidden app. Rust also exposed an Edit folder label. |
| queries | `1e940ba652fc` | 10 | 183 | Calculations, conversion, offline currency, phone, URL, web and settings queries agreed on result text. Both opened the dialer and browser. |
| hide-rename | `1e940ba652fc` | 10 | 404 | Both hid and restored Clock, renamed it and found the new label. |
| app-menu | `929a91aecd2f` | 5 | 117 | Rust showed an extra Add to home action in this build. |
| wellbeing | `929a91aecd2f` | 11 | 404 | Both set a limit and opened Clock through the pause prompt. Focus blocked Settings, but Rust stayed in the drawer while Kotlin returned Home. |
| transfer-self | `e595597002d3` | 6 | 150 | Both restored the populated eight-slot fixture and produced equivalent JSON exports. |
| transfer-cross | `e595597002d3` | 6 | 0 | Both import directions matched the originating app's self-import by preference key, type and value. This count covers the import check only. |
| drawer-search | `730e33aeb350` | 5 | 126 | Both showed the keyboard and the same three results for Ca, auto-opened Settings and returned Home. |
| home-slots | `730e33aeb350` | 11 | 287 | Picking, swapping, removing, undoing, renaming and clearing worked. Rust combined the Undo text and exposed Name as a field hint. |
| appearance | `730e33aeb350` | 14 | 672 | Light, system dark, size and font selections agreed. Scroll positions and visible row counts differed. |
| settings-toggles | `8aeeefe5937e` | 20 | 1,037 | Nine direct toggles and reversals agreed. Contact search showed consent twice. No contact permission was granted. |
| settings-rows | `7f9f86cd0d19` | 78 | 3,376 | Both exercised all 38 rows. The default-app screen, Back destination, browser open counters and empty-slot exports differed. |
| process-death | `7f9f86cd0d19` | 7 | 260 | Both restored Settings scroll position and the Ca query. Rust restored field focus with the keyboard hidden. |
| process-death | `ca1a3ea6348a` | 7 | 275 | The follow-up restored the keyboard, the query, all three matches and each app's original Settings scroll position. |
| rotation | `ca1a3ea6348a` | 20 | 878 | Both kept phones in portrait and rotated at 240 dpi (720 dp width). Both retained the query and picker. Kotlin dismissed the Home, app, slot and theme menus on rotation. Rust kept them open. |
| back-home | `ca1a3ea6348a` | 27 | 887 | All nine Back destinations matched. Home dismissed the Home menu and the empty-slot menu in Rust. Both stayed open in Kotlin. |

The 16 standard scenarios and one repeat of process death yielded 250
checkpoints per side. All 500 had complete captures and no recorded crash
or ANR. Strict comparison still reported differences. For Back/Home, a
runner interruption required a fresh Rust capture. A second attempt found
Settings scrolled to Hidden apps instead of the top. The successful replay
used the same actions and fixture, with a wait for both Settings headings
in the tree regardless of scroll position. The Kotlin capture was unchanged.

Each reported difference is one comparator finding. A single screen can
contribute dozens of findings, and the same key can recur across checkpoints.
Common differences include accessibility reading order on Home, drawer row
focusability and click actions, UI roles, scroll position, and empty
`APP_NAME_n` and `APP_PACKAGE_n` keys written by the Kotlin launcher.

On `ca1a3ea6348a`, the one-shot API 36 probe reported no `focus`, `click` or
`long-click` action on the three Rust Ca result labels. **Probe timing matters.**
Android's ListView installs its accessibility delegate when binding rows with
accessibility enabled. A client connecting after binding can miss that delegate.
On API 34, a UiAutomation connection opened before the swipe and stayed
connected. Camera exposed click, long-click and accessibility focus. Invoking
long-click through the node opened the menu and invoking click opened Camera.

The optional API 36 Camera check also verified both actions on each launcher.
Kotlin and Rust (`ca1a3ea6348a`) both exposed accessibility focus. Only Kotlin reported
`focusable=true` and `ACTION_FOCUS` for the Camera label. Accessibility focus
is distinct from keyboard or D-pad input focus. These checks do not establish
TalkBack speech or physical keyboard navigation. The optional checks ran
separately, on either side of the emulator restart after the memory limit
failure. They have no paired strict score.

The settings-row run surfaced three differences worth checking separately.

- From **Default home app**, Kotlin opened Android's Default apps list and
  Back landed on Home. Rust went directly to the Home chooser and Back landed
  in Settings. The runner records that destination before re-entering Settings.
- Both opened Chrome for About, GitHub and Privacy. Rust preview 11
  (`7f9f86cd0d19`) also persisted three browser opens in `OPEN_COUNTS` and
  wrote `OPEN_COUNTS_DAY`. The reference wrote neither key for those links.
  Settings links, including wallpaper source, were changed after that capture
  to validate their URLs without incrementing app counters. This sweep predates
  that change.
- The returning-user export included eight empty name/package keys for four
  unassigned slots only in Kotlin. The separate populated transfer fixture
  produced matching exports and typed preferences in both import directions.

Rotating the app menu returned Kotlin to the drawer with the keyboard open.
Rust retained the menu with the keyboard hidden in both orientations.
The rotation run tapped Hidden apps with an empty list. Both stayed in
Settings. Back/Home used a separate fixture with YouTube hidden. Both showed
the hidden list, returned to Settings on Back and went Home on Home. Rotation
with a populated hidden list remains unverified. In this later Back/Home
run, both Clock menus had the same actions. Neither had the extra Add to
home row seen in the earlier Rust build.

### Single-build comparison on 2026-12-15

The same Kotlin reference (`f215c91e7432`) and Rust Play debug APK
`654a47992bf7` completed all 16 scenarios on the same API 36 image. The
first Kotlin run timed out tapping Undo. We repeated the complete Home
slots scenario on both builds and used that pair for the comparison.
All 243 checkpoints per side had captures with no recorded crash or ANR.
This run predates the live widget resize fix and release migration changes.

The strict comparator exited 1 with 8,841 differences and an empty allow-list.
They include 3,083 node matches or omissions, 2,258 bounds differences,
1,786 preference differences, 1,388 state differences, 303 action differences
and 11 accessibility state differences. Repeated screens count repeatedly.

- For the two foreground differences, submitting `example.com` reached the
  Google search activity in the Kotlin capture and Chrome first run in the
  Rust capture. Default home app opened the general default-apps list on
  Kotlin and the Home chooser on Rust.
- The two keyboard differences were the app menu after each rotation.
  Rust retained the menu with the keyboard hidden.
- The eight export differences were empty name and package keys for the
  first four unassigned slots saved only by Kotlin. The populated transfer
  fixture exported equivalent JSON, including numerically equal text scales
  written as `1` and `1.0`.

### Unverified behavior

The offline, single-profile pass cannot establish live exchange rates, weather,
wallpaper downloads, network destinations, a granted contacts flow, work or
private profiles, real phone calls, physical-device performance or actual
TalkBack speech. Opening permission and administration screens exercises only
the entry and return paths. Widget provider behavior, accessibility service
actions and production signing require separate checks.
