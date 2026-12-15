# Architecture

Parem builds the GitHub APK and the Google Play bundle from
[`:rust-launcher`](rust-launcher/README.md). Rust implements the launcher
and calls Android's view, widget and service APIs through JNI. One
`singleTask` activity hosts the screens. Android also starts components
such as the notification listener and job service without the activity.

`:app` keeps the Kotlin launcher for comparison and provides shared
resources, version settings and Android-free Rust algorithms. Its Kotlin
sources, layouts and JNI wrapper stay out of the Rust launcher. The optional
`:release-smoke-driver` module (`-PreleaseSmoke`) tests installed builds.

## Code map

### Rust launcher

Start in [rust-launcher/src/](rust-launcher/src/). A module such as
`home.rs` has supporting files in `home/`.

| Area | Start here | What it owns |
| --- | --- | --- |
| Activity | `bridge.rs`, `lib.rs`, `saved.rs` | Android callbacks, per-activity state, page stack, lifecycle, temporary UI state |
| Android views | `ui.rs`, `ui/style.rs`, `events.rs` | View creation, strings, insets, fonts, theme, input listeners, handler tokens and background work |
| Menus and pickers | `sheet.rs`, `sheet/checklist.rs`, `ui/dialog.rs` | Rows, app checklists, time pickers, drag dismissal and stacked windows |
| Home | `home.rs`, `home/slots.rs`, `home/edit.rs` | Single-page layout, fitting, overflow notice, slots, folders, websites and Undo |
| Home input and live information | `home/input.rs`, `home/accessibility.rs`, `home/clock.rs`, `home/updates.rs` | Swipes, letters, accessible actions, clock, weather display, battery and time changes |
| Widgets | `widgets.rs`, `widgets/store.rs`, `widgets/views.rs`, `widgets/picker.rs` | Host lifecycle, binding, configuration, saved IDs, provider checks, selection and resizing |
| Installed apps | `apps.rs`, `apps/list.rs`, `apps/icons.rs`, `apps/intents.rs` | Profile snapshots, package changes, icons, Home role and launching |
| Drawer | `drawer.rs`, `drawer/index.rs`, `drawer/results.rs`, `drawer/views.rs` | Query state, ranking, hidden apps, pickers and recycled list rows |
| Search sources | `omnibox.rs`, `omnibox/`, `drawer/providers.rs`, `drawer/history.rs`, `drawer/routes.rs` | Calculations, conversions, commands, shortcuts, contacts, history and settings targets |
| Setup and settings | `onboarding.rs`, `settings.rs`, `settings/table.rs`, `settings/actions.rs` | Optional setup, cards, row state, click handling and return from Android settings |
| Calm | `calm.rs`, `calm/gate.rs`, `calm/usage.rs`, `calm/grayscale.rs` | Focus, launch decisions, app limits, pause, screen-time queries and grayscale |
| Services | `services/lock.rs`, `services/quiet.rs`, `services/listener.rs`, `pairing.rs` | Lock consent and services, quiet notifications and Full-only on-device setup |
| Background jobs | `network.rs`, `network/jobs.rs` | JobScheduler for wallpaper, theme and the end of timed Focus |
| Network access | `network/http.rs`, `network/weather.rs`, `network/wallpaper.rs`, `omnibox/rates.rs` | Bounded HTTPS reads, place search, forecasts, wallpaper and currency rates |
| Local data | `prefs.rs`, `documents.rs`, `documents/settings.rs`, `documents/font.rs`, `crash.rs` | Typed preferences, import/export, custom fonts, restore and optional diagnostics |

### Shared Rust core

The launcher imports modules from [app/src/main/rust/src/](app/src/main/rust/src/)
by path in `rust-launcher/src/lib.rs`. Keep them independent of Android.
The same source files run in the Kotlin comparison app through a separate
JNI wrapper.

| Modules | Decisions and data |
| --- | --- |
| `gesture.rs`, `home.rs`, `policy.rs` | Letter recognition, swipes, profiles, slots, widget setup, launch, grayscale and notification rules |
| `search.rs`, `query.rs`, `math.rs`, `action.rs` | Packed UTF-16 label ranking, suggestions, auto-launch, numeric results, quick actions and web targets |
| `schedule.rs`, `wellbeing.rs` | Focus windows, timers, solar times, pause, weather rounding and usage freshness |
| `usage.rs`, `lookback.rs` | Foreground sessions in event order, daily totals and the check for events before the query window |
| `wallpaper.rs` | Image sampling before Android decodes the bitmap |
| `import.rs`, `preferences.rs`, `stored.rs` | JSON bounds, preference types, value ranges and stored list formats |

### Kotlin comparison app

Android code starts in [app/src/main/java/com/parem/launcher/](app/src/main/java/com/parem/launcher/).
`MainActivity.kt` hosts Navigation fragments, ViewBinding and the widget
host. `MainViewModel.kt` loads apps and dispatches selections. The screen
controllers live in `ui/`, `ui/home/` and `ui/settings/`. `data/Prefs.kt`
and managers in `helper/` own settings and feature state.

Keep the declarations in `helper/NativeCore.kt` aligned with
`app/src/main/rust/src/lib.rs`, including array formats and enum ordinals.
`scripts/rust-bridge.test.mjs` compares JNI types. Cover new calls in
`NativeCoreTest` on ART, including null and error cases. Check the ARM64 run
after changing bindings or the compiler. JNI booleans, including
`ExceptionCheck`, are unsigned bytes. Other register bits can be nonzero
on ARM64.

The comparison app's JVM tests are in `app/src/test/` and `app/src/testFull/`,
and its instrumented tests are in `app/src/androidTest/`. See the
[parity runs](rust-launcher/tests/parity/README.md) for cross-app comparisons.

## Conventions

### JNI and callbacks

- Keep class names, descriptors and native exports in sync with
  [tools/src/adapters.rs](rust-launcher/tools/src/adapters.rs). The build
  checks exports. [jni-names.mjs](rust-launcher/tests/jni-names.mjs) checks
  platform calls against the SDK and reports names it cannot resolve.
  Inspect dynamic calls and exercise the feature on Android.
- Wrap native entry points with `bridge::guard`. Report the method and error
  kind only. Exception text, panic messages, searches and app names can
  expose private data.
- JNI references are local to the callback unless explicitly promoted to
  `GlobalRef`. Keep `Ui` and views on the main thread. Use
  `Ui::background_work` for worker tasks with the application context.
  Deliver a result only while its activity, screen, row group or dialog
  still owns the callback. Use `Ui::persistent` for work that must outlive
  a page redraw and recheck the relevant generation before applying it.
- `saved.rs` uses Android instance state for temporary search text and scroll
  position. Restore the page without replaying a launch, permission request
  or picker. Private results stay out of saved state.

### Storage and network

- The main SharedPreferences file is `com.parem.launcher`. Read it through
  `prefs.rs`. Use `Ui::set_group` for related writes. Base first-run defaults
  on the original snapshot, before adding keys. A store containing only
  device state is fresh for text size.
- Update the shared schema in `app/src/main/rust/src/preferences.rs` and
  register numeric keys in `documents/settings.rs` (`LONG_KEYS`,
  `FLOAT_KEYS`). Keep comparison types in `Prefs.kt` aligned. Exercise a
  settings round trip with values small enough to fit in an Int.
- `EXCLUDED` lists settings that stay local during export/import.
  `prefs.rs` also lists `DEVICE_KEYS`, excluded from JSON and cleared
  after restore or device transfer. Mirror shared rules in
  `Prefs.exportExcludeKeys` and `Prefs.deviceOnlyKeys`.
- History and quiet-notification keys have separate preference files,
  excluded from settings export, cloud backup and device transfer. Review
  both `backup_rules.xml` and `data_extraction_rules.xml` in
  `app/src/main/res/xml/` before adding a file. Opt-in crash reports live
  in `noBackupFilesDir`.
- Keep the numeric job IDs in `network.rs` stable. The Rust launcher uses
  Android's JobScheduler. On the first resume after a Kotlin upgrade, retire
  the default and Android 14+ WorkManager namespaces before deleting its
  database. Cancel only WorkManager jobs. Test again after reboot.
- The launcher contacts Open-Meteo, the ECB, the wallpaper list on GitHub
  Pages, its image hosts and a fixed Unsplash fallback. Update
  `web/privacy.html`, `docs/play/data-flows.md` and the `NonFreeNet` text in
  `docs/fdroid/com.parem.launcher.yml` when hosts or transmitted data change.
  Coordinate public policy changes with release prep.

### Views and launches

- Use `Ui::text` and `Ui::title` for text and `Ui::sheet` for menus.
  `Ui::child_sheet` keeps the parent open. Use the existing row types for
  state, roles and feedback. See [the design rules](docs/design/DESIGN.md).
- Route apps and shortcuts through `Ui::launch` and `Ui::launch_shortcut`.
  Preserve the action on external intents and use `Ui::start_gated`.
  Under Focus, a missing default handler requires an allowed candidate.
  Keep implicit web search behind the hidden-app check. Direct app launches
  increment daily counts. Default system intents, URLs and web searches do not.
- The dialer, camera gesture, alarm/timer/calendar commands, settings and
  recovery actions, and taps on an installed widget have separate paths.
  Selecting a camera app in the drawer, a slot or an app gesture goes
  through the normal launch gate.
- In the comparison app, a fragment checks its binding before updating
  views. Use `BottomSheetMenu` and tie sheets to the view lifecycle with
  `dismissOnDestroy`. A separate dialog needs e-ink motion handling and
  `CustomFont.follow`. Gate launches before `MainViewModel.selectedApp`.

## Traps a new maintainer should know

1. **Keep the invisible lock target.** In `services/lock.rs`,
   `install_lock_target` creates a one-dp `FrameLayout` with a no-op click
   handler. `lock_for` calls `performClick`. The accessibility service checks
   the click type, package, class and `lock_layout_description` before
   locking. Hide the node through the `LockTarget` delegate. Setting
   `IMPORTANT_FOR_ACCESSIBILITY_NO` on this target suppresses the event.
   Gradle uses `app/src/main/res/xml/accessibility_service_config.xml` for
   release and debug package filters. Cargo uses the file of the same name
   in `rust-launcher/res/xml/`. Keep the scope limited to clicks inside Parem. An active device
   admin can lock when the service is unavailable. The Kotlin equivalent
   is `HomeGesturesController.lockPhone()` and `HomeFragment`'s `R.id.lock`.
2. **Preserve widget ownership.** Keep host ID 1024, Android allocations,
   `WIDGET_IDS`, `WIDGET_HEIGHTS` and `WIDGET_PROVIDERS` aligned. Include
   legacy `WIDGET_ID` and pending binds in orphan checks. Update the store
   before calling `delete` in `widgets.rs` to release an allocation and
   evict its cached view. Reuse a healthy view only for the same provider,
   profile, package stamp and configuration. Android shares the widget
   callback across activities for host 1024. Only the most recent registration
   can stop listening. In the comparison app use
   `HomeWidgetController.restoreWidgets()` and the host's
   `deleteAppWidgetId` to keep `WidgetViewCache` in sync.
3. **Home slots are numbered 1 through 8.** `Slot::save` in `home/slots.rs`
   keeps `APP_<field>_<slot>` and the folder JSON in sync. Kotlin's
   `FLAG_SET_HOME_APP_1` through `FLAG_SET_HOME_APP_8` also serve as slot
   numbers when renaming. Preserve the single page and the overflow notice.
4. **Screen time replays usage events.** `calm/usage.rs` and
   `calm/usage/reader.rs` feed the shared session and lookback algorithms.
   Android's summary API gives different totals. Keep event order and
   inspect unmatched closes before Android reuses its event object.
5. **App caches depend on packages and profiles.** Check
   `apps::package_stamp()` and the current generation before applying a
   lookup. Use a time limit in services that can outlive the package
   monitor. A private profile can lock without a package change. Drop
   private labels, rows and pending launches when access changes and keep
   private icons out of the reusable cache.

## Tracing the code

1. **Tap a drawer app.** `drawer.rs` handles the row in `choose`. A picker
   dispatches `Ui::picked`. An ordinary tap reaches `Ui::launch` in
   `apps/intents.rs`, then `calm/gate.rs` checks Focus, limits and pause
   before Android opens the selected profile's app.
2. **Type `5 km in mi`.** `drawer.rs` runs `change` and `update_query`.
   `drawer/results.rs` filters apps and selects a hint. `omnibox::resolve`
   uses the shared `query.rs` and `math.rs` rules. Tap or press Enter to copy.
3. **Toggle a setting.** Find its English resource key in
   `app/src/main/res/values/strings.xml` or `rust-launcher/res/values/`.
   Search `settings/table.rs` for that key. `settings/actions.rs` handles the
   click. `settings.rs` refreshes the visible and spoken values that changed.

Install a debug APK and exercise the changed screen. For state changes, also
leave it, return and verify the result after restarting the launcher.

## Build & release

The next release upgrades v6.3.1 directly to `:rust-launcher`. Both versions
use `com.parem.launcher`, the same component names and the same preference
and widget stores. Keep the signing key for each distribution channel.
`:app` still holds the shared version and SDK settings, resources and portable
Rust code. Its Kotlin UI is useful for comparisons and regression tests.

### Build and test

Use the [Rust build guide](rust-launcher/README.md) for prerequisites, paths
and the four package IDs. The two distribution tasks are

```sh
./gradlew -PrustLauncher :rust-launcher:assembleFullRelease :rust-launcher:bundlePlayRelease
```

Gradle generates adapters and resources per edition. Cargo builds locked
dependencies with the compiler and Android targets in
`rust-launcher/rust-toolchain.toml`. Both debug and release use optimized
native code. `rust-launcher/tests/check-package.mjs` checks the manifest,
DEX classes, lock service, ABI libraries and 16 KiB alignment. Use
`--release` for the production ID, version and release flags.

Full includes on-device grayscale setup, its private receiver, notification
permission and wording from `app/src/full/res/`. Play excludes them.
The [Rust CI workflow](.github/workflows/rust-launcher.yml) checks both
editions and the adapter generator, runs Android UI tests and updates a
v6.3.1 debug install on an emulator. JVM, instrumentation and Rust core
tests for the comparison app remain in the existing workflows.

`debug-build.yml` uploads the two Rust debug APKs as `app-debug` for 14 days.
A manual run also signs a Full release APK and a Play bundle with disposable
keys for `play-check`. Both use the production ID. Use a clean test device
for them. They cannot update published installs. The `Rust release smoke`
workflow exercises each edition using a separate test driver.

### Prepare a tag

1. Record behaviour changes under `[Unreleased]` in `CHANGELOG.md`. Update
   [data flows](docs/play/data-flows.md) and [privacy](web/privacy.html)
   for changes to storage, logging, network requests or named settings paths.
   Pages publishes on merge to master, so keep claims accurate for users
   on the published version too.
2. Patric runs [the device checklist](docs/RELEASE_CHECKLIST.md). Then
   increase `versionCode` and set `versionName` in `app/build.gradle`.
   Add `fastlane/metadata/android/en-US/changelogs/<versionCode>.txt` and
   `docs/releases/<tag>-notes.md`. Move the changelog entries under the
   version and start a fresh `[Unreleased]` section.
3. Patric pushes the matching `v*` tag. The [release workflow](.github/workflows/release.yml)
   checks the unsigned Full APK and Play bundle against that tag before
   signing. Gradle and Cargo run without either keystore. Separate steps
   pass each key to `scripts/sign-rust-release.sh`, which checks its
   certificate, signs the file, verifies it and removes the temporary key.
4. The workflow rechecks the signed packages, keeps `play.aab` in the
   `play-<tag>` run artifact for 90 days and publishes only
   `ParemLauncher-<tag>.apk` on GitHub. Rust uses generated Android callback
   classes and stripped native libraries. There are no R8 mapping files.

The Full step reads `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS` and
`KEY_PASSWORD`. Play uses `UPLOAD_KEYSTORE_BASE64`, `UPLOAD_KEYSTORE_PASSWORD`
and `UPLOAD_KEY_ALIAS`. The upload key uses the store password. Keep the
certificate pins in the signer and the following record in sync.

### Play App Signing

- Google holds the Play app-signing key. `release.yml` signs the Play bundle with a separate upload key: RSA 4096, alias `parem-upload`, valid to 2076, certificate SHA-256 `D3:FC:30:BC:93:17:90:5D:CD:74:C3:98:55:DA:71:A7:F3:EF:33:85:75:FF:96:7E:0E:3A:E2:0F:B0:02:F4:94` (it matched the upload key shown in Play Console on 2026-12-09). Check the bundle's certificate against it before an upload. The upload key can be reset in Play Console. The manual `play-check` bundle from `debug-build.yml` is signed with a debug key and is never an upload candidate.
- The release keystore (certificate SHA-256 `e3f739b2acf8094cbd61fe6016c532d6b102af36f8fb3b083c89dd78cf0fbc0f`, RSA 2048, valid to 2053; it matched the published v6.3.0 APK on 2026-12-09) signs the GitHub and F-Droid APK and is never given to Play. It cannot be replaced: installs from those channels accept updates only from it. GitHub secrets are write-only, so keep an offline backup of both keystores and their passwords.
- Play and GitHub builds carry different certificates. Moving between them means uninstalling, which erases app data, so users export their settings first.
- The F-Droid recipe (`docs/fdroid/com.parem.launcher.yml`) names the release certificate in `AllowedAPKSigningKeys`.
- Android developer verification ties `com.parem.launcher` to signing keys. Register both certificates: the release key's and Play's, from the Play App Signing page.

## Known issues / debt

- A failed weather fetch shows no indicator. The temperature dims at three
  hours and disappears at 24 hours. See `network/weather.rs`,
  `home/clock.rs` and the shared `wellbeing::weather_level`.
- Letters and swipes share a touch stream. A stroke can count as a swipe
  until `home/input.rs` captures the letter. Check fast strokes on hardware.
- Minute ticks refresh the Home clock without rereading usage history.
  In split screen, the screen-time total can lag until the next full refresh.
