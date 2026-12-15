# Architecture

The `app` module contains a Kotlin Android launcher and a Rust core. It uses classic Views with ViewBinding, one main activity and Navigation-component fragments. It has no database or DI framework. A second module, `release-smoke-driver`, is included only with `-PreleaseSmoke` (`minified-release-smoke.yml`). Android code lives under `app/src/main/java/com/parem/launcher/`. JVM tests live in `app/src/test/` (plus `app/src/testFull/` for the `full`-only adb code) and instrumented tests in `app/src/androidTest/`.

## Code map

```
MainActivity.kt            Single activity. Hosts the nav graph, the AppWidgetHost,
                           ActivityResult launchers (widget bind/configure, device
                           admin, launcher selector), theme bootstrapping.
MainViewModel.kt           Shared across all fragments (activity-scoped). App list
                           loading, app launching, screen-time queries, weather,
                           WorkManager scheduling, and selectedApp(flag) dispatch.
ParemApp.kt                Application: installs CrashReporter; WorkManager is
                           built on first use, not at startup.
ParemBackupAgent.kt        Clears Prefs.deviceOnlyKeys after a restore or transfer.

ui/
  HomeFragment.kt          Home screen shell: lifecycle, observers, click/long-press
                           dispatch, navigation, status bar. Constructs and wires
                           the home/ controllers and HomeWidgetController.
  HomeWidgetController.kt  The entire multi-widget system (pick/bind/configure/
                           restore/resize/reorder/remove). Created in
                           HomeFragment.onViewCreated, released in onDestroyView.
  home/                    One class per home-screen concern, mirroring
                           HomeWidgetController's shape (fragment/binding/prefs/
                           viewModel in the constructor, isActive()-guarded async):
                           HomeSlotsController (the 8 app slots, dynamic fitting +
                           homeAppsCapacity publishing, slot menus, folders,
                           launch/limit-check flows), HomeGesturesController
                           (swipe/touch listeners, gesture-letter overlay, gesture
                           actions, torch, lock), HomeClockController (date/time/
                           weather rendering, clock/calendar taps, screen-time row).
  AppDrawerFragment.kt     App list + omnibox search (apps, calculator, unit and currency
                           conversion, dial, web, quick actions, contacts and settings). The active mode
                           is a single OmniboxMode (sealed, declared in
                           helper/OmniboxResolver.kt).
  AppDrawerAdapter.kt      Drawer rows and single-match auto-launch.
  AppMenu.kt               The app long-press menu and rename, shared by drawer and home.
  AppPickerAdapter.kt      Searchable app checklist inside the Focus, folder,
                           time-limit and quiet-list sheets.
  SettingsFragment.kt      Binding lifecycle, constructs/wires the settings/ cards,
                           and the ActivityResult launchers (import, contacts,
                           notifications, font file).
  settings/                One class per settings card, mirroring HomeWidgetController's
                           shape (fragment/binding/prefs[/viewModel] in the constructor,
                           a bind() that populates + wires clicks + observers):
                           AppInfoSettingsCard, HomeScreenSettingsCard,
                           AppearanceSettingsCard, GesturesSettingsCard,
                           WellbeingSettingsCard. Each card populates the rows it
                           handles clicks for. Plus two sheets: showWeatherSettings
                           (WeatherSettingsDialog.kt) and GestureLetterConfigDialog.
                           SettingsSearchIndex lists every row the omnibox can
                           open; SettingsRowAccessibility gives rows their
                           switch/value accessibility state.
  BottomSheetMenu.kt       THE way to build bottom sheets (handle + title + rows).
  BadHabitDialogs.kt       Launch gate for limited apps (mindful pause, "limit
                           reached" warning) + time-limit picker. Home app launches
                           use HomeSlotsController.launchApp; drawer app launches
                           check the gate when the app has a limit or pause. Web
                           opens use gateWebOpen to select and gate the handler.
                           Omnibox quick actions and dial intents bypass this gate.
  QuietListSheet.kt        Quiet notifications: turn-on flow, access sheet, the quiet list.
  GrayscaleSheet.kt        Grayscale grant sheet, trigger toggles, the app menu's row.
  LockConsentSheet.kt      Accessibility disclosure before the lock gesture works.
  CrashReportSheet.kt      Offers a saved crash report after the next start.
  CreateFolderDialog.kt, WebsiteDialog.kt  Folder and website-shortcut sheets.
  Motion.kt                Window and view animations; off on e-ink and when system animations are off.
  FocusModeDialog.kt, ScreenTimeGraphDialog.kt, ScreenTimeLimitDialog.kt,
  GestureLetterOverlayView.kt, ScreenTimeGraphView.kt, Onboarding*.kt

helper/
  One object per feature, each owning its own SharedPreferences keys:
  FocusModeManager, AppLimitManager (+ mindful-pause opt-in; logic in
  MindfulPause), FolderManager (class),
  GestureLetterManager, WeatherManager (Open-Meteo),
  DoubleTapActionManager, ThemeScheduleManager (+ Worker), IconPackManager,
  FontChoice (the Font setting's numbers and theme overlays) + CustomFont
  (the user's font file, handed to each window's text views),
  AppIconCache (byte-bounded LRU of pre-rendered default app icon bitmaps),
  WallpaperWorker, ExpressionEvaluator (omnibox calculator),
  UnitConverter (omnibox unit conversion),
  ContactMatcher (Android-free contact match/rank) + ContactSearchManager
  (the sole ContactsContract query, opt-in behind READ_CONTACTS),
  PackageChangeTracker (LauncherApps callback → cache-invalidation stamp),
  AppListRebuilder (Android-free filter/sort over the cached raw app query),
  AppListSource.kt (the raw LauncherApps query + stamp-keyed snapshot cache,
  installed-package/user-handle lookups), WallpaperUtils.kt (wallpaper/bitmap
  ops + daily-wallpaper HTTP fetch), SystemActions.kt (system intents:
  notification drawer, dialer/camera/alarm/calendar, app info, uninstall,
  accessibility check),
  Utils.kt (small leftovers: toasts, theme/color helpers, clipboard,
  openUrl, default-launcher checks) / Extensions.kt (free functions),
  usageStats/ (UsageEvents parsing) behind UsageStatsHelper (the queries
  callers use),
  LaunchGate (the block/open/pause/limit decision BadHabitDialogs shows),
  FocusSchedule (weekly focus windows, read from the clock at check time),
  GrayscaleController + GrayscalePolicy (system grayscale via the daltonizer;
  needs WRITE_SECURE_SETTINGS),
  notifications/ (quiet notifications: QuietNotificationListener service,
  QuietNotificationsManager state, QuietFilter rules),
  CurrencyConverter + CurrencyRates (omnibox currency, ECB rates fetched at
  most daily),
  SettingsSearch (matches a query to a settings row),
  CrashReporter (opt-in crash capture to noBackupFilesDir),
  StoredEntries (widget IDs, app limits, open counts and gesture mappings),
  WidgetIdBookkeeping.kt (pending results, widget ID reconciliation + WidgetViewCache).
  MyAccessibilityService.kt  Locks the screen (see "Traps" below).
  FakeHomeActivity.kt        Default-launcher switching trick.

data/
  Prefs.kt                 Typed facade over the main SharedPreferences file,
                           plus JSON export/import (settings backup).
  Constants.kt             Flags, URLs, enum-ish objects.
  AppModel.kt, FolderData.kt

listener/
  OnSwipeTouchListener (gesture detection), DeviceAdmin.
```

## Rust launcher

The optional [Rust launcher](rust-launcher/README.md) can run on its own. Cargo produces a side-by-side APK. With `-PrustLauncher`, the Android Gradle plugin builds update-compatible packages from the same sources. All Parem app logic in these packages lives in Rust. Android still runs the activity, services, widgets and native views. The build tool emits the small JVM classes that forward Android callbacks into the library.

- `rust-launcher/src/lib.rs` owns the activity state, page stack and lifetime of Android references. `bridge.rs` handles callbacks and traps unwinding at JNI boundaries. `events.rs` scopes callbacks to the activity, screen, sheet or visible rows. Discard delayed results when the owner changes.
- Build a menu with `Ui::sheet`, and use `child_sheet` to keep the parent open. Use the existing launch gate for all shortcuts. Keep the lock target and service package filters aligned with each installation ID. See the lock and widget traps below.
- `prefs.rs` reads the existing typed preferences. Register device-local and exported keys on both paths. Keep widget host IDs, component names, profile-qualified targets, schedule IDs and stored numeric values stable. `saved.rs` uses Android instance state for temporary search text and position.
- Keep Android class and method signatures in `tools/src/adapters.rs` and the exported Rust functions in sync. The APK builder checks native exports, and `tests/jni-names.mjs` checks platform calls against the SDK. Neither check can exercise an OEM service. Use the device checklist for those.

## Rust core

The Kotlin helpers keep their caller-facing APIs. Only `helper/NativeCore.kt` declares native methods. Match their names, array formats and enum ordinals in `app/src/main/rust/src/lib.rs` and the corresponding modules. Rust retains no Java references or user data. `scripts/rust-bridge.test.mjs` compares argument and result types. Add coverage in `NativeCoreTest` for every new call, including null and error cases where applicable.

Keep JNI booleans as unsigned bytes at the boundary, including the return value of `ExceptionCheck`. An ARM64 caller cannot rely on the other register bits being zero. The smoke suite repeats `NativeCoreTest` with the ARM64 library on emulators that advertise ARM64 support. Check that run when changing JNI bindings or the compiler.

- `gesture.rs` classifies turns, compacts long strokes and recognizes letters. The overlay reuses one coordinate buffer. Historical motion samples affect recognition. Only the current sample controls capture. The last pair is reserved for release.
- `home.rs` handles app visibility, profile decisions, picker and drawer rows, placement, widget setup, input and display rules. Android retains profile identities, view references, provider lookups and recovery from service failures.
- `policy.rs` handles swipe, launch, app menu, grayscale and quiet-notification decisions. The quiet list passes tracking flags and timestamps. Notification keys, message content and platform actions stay in Kotlin.
- `search.rs` ranks packed UTF-16 labels, selects settings, contacts and shortcuts, and orders usage weights. Kotlin owns normalization, raw ignore-case comparisons and platform collation. The drawer's index must change under the same lock and generation as its gated rows. Contact numbers stay outside the index.
- `query.rs`, `math.rs` and `action.rs` handle omnibox modes, auto-launch, arithmetic, units, currencies, quick actions, history and web targets. Kotlin supplies the runtime's Unicode classes, validates URIs, owns the rates cache and formats localized output.
- `schedule.rs` evaluates focus windows, timers and solar times. Kotlin supplies local wall time and the date's offset at noon. `wellbeing.rs` handles focus and grayscale state, mindful pauses, weather rounding, screen-time freshness, speech and weekly comparisons.
- `usage.rs` replays each query in log order and aggregates foreground spans and daily totals. `lookback.rs` compacts pairs of tagged package IDs and timestamps into the same buffer, one row per package. IDs are local to the query. Run the guardian before Android reuses its event object.
- `wallpaper.rs` picks a sample size from the source and screen dimensions before Android decodes an image.
- `import.rs` checks JSON nesting on bounded bytes. `preferences.rs` checks the import schema, numeric domains and CSV pairs. `stored.rs` parses saved widget lists, gesture mappings, counts and limits. Kotlin decodes UTF-8 strictly, supplies registered Long and Float keys, materializes validated values and commits them to SharedPreferences.

## Conventions

- **Storage**: core launcher state is in SharedPreferences `"com.parem.launcher"` (`Prefs.PREFS_NAME`), through `data/Prefs.kt` or feature managers in `helper/`. Search history and quiet-notification keys use separate SharedPreferences files, excluded from settings export and backup. Opt-in crash reports are files in `noBackupFilesDir`. When adding a key that must survive settings export/import with a specific type, register it in `Prefs.LONG_PREF_KEYS`/`FLOAT_PREF_KEYS`; `PrefsRegistrationTest` fails on an unregistered Long or Float key. Add device-specific keys to `exportExcludeKeys`, and keys that describe this phone's current state to `deviceOnlyKeys` instead: they are excluded from export too, and `ParemBackupAgent` clears them after a restore or device transfer. A new SharedPreferences file must also be excluded in `res/xml/backup_rules.xml` and `res/xml/data_extraction_rules.xml`, or cloud backup takes it.
- **Network**: the app contacts Open-Meteo, the ECB, the wallpaper list on GitHub Pages, the image hosts it names and a fixed Unsplash fallback. A new host, or a change to what is sent, must also go into `web/privacy.html`, `docs/play/data-flows.md` and the `NonFreeNet` text in `docs/fdroid/com.parem.launcher.yml`; nothing checks that they agree.
- **Bottom sheets**: build them with `ui/BottomSheetMenu`. Don't hand-assemble LinearLayouts.
  A sheet built outside `BottomSheetMenu` (a direct `BottomSheetDialog`) must call `disableAnimationsOnEink()` before it shows, or it slides on e-ink.
  A sheet opened from a fragment must be tied to it with `dismissOnDestroy(viewLifecycleOwner)`: dialogs belong to the activity's window, so Home would otherwise pop the fragment and leave the sheet up with callbacks into a dead fragment.
- **App launching and selection**: use `MainViewModel.selectedApp(appModel, flag)`; the `flag` constants in `Constants` say what the selection means (launch, set home slot N, set swipe app, …). The app drawer is reused for "pick an app" flows via these flags. Gate limited apps before dispatch; `selectedApp` alone does not supply the mindful-pause or limit gate. Resolved external intents preserve their action and use `gateIntent`; under Focus unknown handlers fail closed. Focus exemptions: dialer, the camera gesture, omnibox alarm/timer/event quick actions, Settings and recovery flows, and placed-widget configuration/taps. A camera app opened via an app slot, drawer, or configured app gesture is gated normally.
- **Fragments** hold `_binding` nullable + `binding` accessor; async callbacks must check `isAdded` / `_binding != null` (or `isActive()` in HomeWidgetController) before touching views.
- **Home app slots** are 1-8, stored per-slot via `prefs.getHomeApp*(slot)` / `setHomeApp*(slot, …)`.
- **Fonts**: the built-in fonts are theme overlays (`helper/FontChoice`); the user's own file is `helper/CustomFont`, which `CustomFont.follow` hands to the text views of one window, called once per window (the activity's and each dialog's). A dialog window built outside `BottomSheetMenu` must call `CustomFont.follow` on its decor view (`Motion.showPopup` does it for platform dialogs), and a view's style is changed with `setTypeface(typeface, style)`, never `setTypeface(null, …)`, or the custom family is lost. Text drawn by hand asks `CustomFont.active`, then the theme.

## Traps a new maintainer should know

1. **The invisible `lock` view is load-bearing.** `HomeFragment`'s `R.id.lock -> {}` click handler looks dead but isn't: `HomeGesturesController.lockPhone()` calls `binding.lock.performClick()`, and clicking that FrameLayout emits an accessibility event which `MyAccessibilityService` matches *by contentDescription* to run `GLOBAL_ACTION_LOCK_SCREEN`. Renaming `lock_layout_description` or removing the view (or its no-op handler) breaks every lock gesture (double tap and swipe actions) whenever the accessibility service is on. The device-admin fallback is used only when the service is off (`helper/LockServiceCheck`). The service also only receives clicks from the packages in `android:packageNames` (`res/xml/accessibility_service_config.xml`), so a new application id or suffix must be added there (the `.perf*` measurement builds are not, and cannot lock).
2. **Widget IDs are stateful three ways**: the AppWidgetHost allocation, `prefs.widgetIds` (CSV), and `prefs.widgetProviders` (id:component map, written on add, swap and legacy migration and dropped on removal; only tests read it, and a widget the OS invalidated shows as unavailable with Swap and Remove rather than being re-bound). `HomeWidgetController.restoreWidgets()` reconciles the host allocations with `prefs.widgetIds`; keep all three in sync when touching widget code. A fourth, activity-scoped store, `MainActivity.widgetViews` (`WidgetViewCache`), keeps host views across Home rebuilds: any new path that deletes an ID must go through `appWidgetHost.deleteAppWidgetId` (which evicts), and a cached view is reused only for the same provider@profile, package stamp and configuration.
3. **`FLAG_SET_HOME_APP_1..8` are the literal ints 1..8**, and the app-drawer "rename" path writes `prefs.setHomeAppName(flag, …)` using the flag as the slot number.
4. **Screen-time numbers come from `helper/usageStats/`**, a hand-rolled UsageEvents aggregator (see `UnmatchedCloseEventGuardian`), not `queryUsageStats` — Android's summary API is wildly inaccurate.
5. **The app list is cached against a package-change stamp** (`helper/PackageChangeTracker`); any new cache of package-derived data must check that stamp too — bypassing the tracker will serve stale data after installs/uninstalls/updates. The stamp only moves while `MainViewModel` exists, so a cache read from a listener, worker or service also needs a time limit.

## Tracing the code

Follow a user action through the layers instead of reading files top to bottom.

1. **Tapping an app in the drawer.** `AppDrawerAdapter` passes the row click to `AppDrawerFragment.onAppClick()`. The fragment handles the Private Space header, then `launchSelectedApp()` checks the launch gate (`checkBadHabitAndLaunch`) and calls `MainViewModel.selectedApp(appModel, flag)`. The same drawer serves every "pick an app" flow. The `FLAG_` constants in `data/Constants.kt` say which one, and `selectedApp` branches on them.
2. **Typing `5 km in mi` in the drawer.** `AppDrawerFragment.updateOmniboxState()` calls `OmniboxResolver.resolve()`. It tries calculator, unit conversion, currency, dial, leading-space web search, quick actions, contacts and settings, in that order; the first that resolves the query wins. The drawer filters the app list alongside. `OmniboxResolverTest` and `UnitConverterTest` hold the parser contracts.
3. **Flipping a settings toggle.** `SettingsFragment` hands its rows to the cards in `ui/settings/`. A card can own rows in more than one visual section, so find the owner by searching `ui/settings/` for the row's view id from `fragment_settings.xml`.

Finding things:

- Code behind a visible label: search `app/src/main/res/values/strings.xml` for the text, then search the code for `R.string.<name>`.
- Where a pref lives: search for its key. A key in `Prefs.kt` is core state; a key in a `helper/` manager belongs to that feature.
- Why code looks odd: `git log -L :funcName:path/to/File.kt`. Some code inherited from Olauncher is load-bearing; read trap 1 before removing anything that looks dead.

Compiling is not verification for a UI change. Install the debug APK and use the changed screen.

## Build & release

- Flavours: `play` is the Google Play bundle. `full` is the APK for GitHub and F-Droid. Both flavours use the same applicationId; signing may differ by distribution channel. `full` adds in-app adb pairing, in `app/src/full/` (`helper/adb/`, `AdbConnectPorts`, `GrayscalePairing`, its receiver, POST_NOTIFICATIONS and the pairing strings in `res/values`, `values-de` and `values-et`). `play` has none of that code, and `scripts/check-play-build.sh` fails CI if any comes back (`docs/design/DECISIONS.md`). Shared code reaches the difference only through `helper/ChannelFeatures`, which exists once per flavour. Strings in `app/src/full/res/` override the wording in `main`, which is Play's.
- Debug: `./gradlew assembleFullDebug` → `app/build/outputs/apk/full/debug/app-full-debug.apk`, likewise `play` (package id gets a `.debug` suffix so it installs alongside release). CI: `.github/workflows/debug-build.yml` runs tests + build of both flavours on every master push that changes more than documentation (or manually via workflow_dispatch) and uploads the APKs as an artifact. A manual run also builds the `full` release APK and `play` bundle, signed with that run's debug key, as a `play-check` artifact: the way to prove the bundle before a tag, because `release.yml` publishes. Note the CI debug keystore differs per run — updating a CI-built debug install usually needs an uninstall first.
- Tests: JVM tests cover pure logic; run both flavour tasks, `testFullDebugUnitTest` and `testPlayDebugUnitTest`. Instrumented tests run on CI emulators. Neither replaces a real-device check for gestures, accessibility, permissions and device-specific behaviour.
- Every behavior-changing PR adds an entry under `## [Unreleased]` in CHANGELOG.md; at release time, rename that section to the version and prepend a fresh `## [Unreleased]`.
- Privacy page: every master push that touches `web/**` publishes `web/privacy.html`, so it must describe the build users run. A change to what Parem stores, which hosts it contacts or a settings path the page names goes into `web/privacy.html` and `docs/play/data-flows.md` in that version's release-prep PR, not earlier. Release builds keep `Log.*` calls, so anything logged counts as data handled.
- Release: run the device pass in [`docs/RELEASE_CHECKLIST.md`](docs/RELEASE_CHECKLIST.md) first. Then bump `versionCode`/`versionName` in `app/build.gradle`, add `fastlane/metadata/android/en-US/changelogs/<versionCode>.txt` and a CHANGELOG.md entry, add `docs/releases/<tag>-notes.md`, then push a tag matching `v*` → `.github/workflows/release.yml` builds the `full` APK signed with the release key (secrets `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD`) and the Play bundle signed with the upload key (`UPLOAD_KEYSTORE_BASE64`, `UPLOAD_KEYSTORE_PASSWORD`, `UPLOAD_KEY_ALIAS`). It uploads the AAB and R8 `mapping.txt` as the run's `play-<tag>` artifact for 90 days before attaching the APK to a GitHub release; the AAB and mappings are not public release assets. The AAB carries the same mapping as `BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map`, so a Play upload needs no separate file.
- `app/rust.gradle` runs Cargo with `--locked` in `app/src/main/rust`. The toolchain file pins Rust and targets, `Cargo.lock` pins crates and `app/build.gradle` pins the NDK. `buildRustHost` supplies the JVM test library. `packageRust` stages only the arm64-v8a, armeabi-v7a, x86 and x86_64 libraries before AGP merges JNI inputs. A debug APK also uses optimized Rust. The APK check in `scripts/check-rust-apk.sh` covers the four binaries, exports and 16 KiB alignment. `NativeCoreTest` exercises the calls on ART.
- Android dependency versions live in `gradle/libs.versions.toml`. The build uses AGP 8.9.1, Gradle 8.11.1, Kotlin 2.1.20 and JDK 17+ (21 works).

### Play App Signing

- Google holds the Play app-signing key. `release.yml` signs the Play bundle with a separate upload key: RSA 4096, alias `parem-upload`, valid to 2076, certificate SHA-256 `D3:FC:30:BC:93:17:90:5D:CD:74:C3:98:55:DA:71:A7:F3:EF:33:85:75:FF:96:7E:0E:3A:E2:0F:B0:02:F4:94` (it matched the upload key shown in Play Console on 2026-12-09). Check the bundle's certificate against it before an upload. The upload key can be reset in Play Console. The manual `play-check` bundle from `debug-build.yml` is signed with a debug key and is never an upload candidate.
- The release keystore (certificate SHA-256 `e3f739b2acf8094cbd61fe6016c532d6b102af36f8fb3b083c89dd78cf0fbc0f`, RSA 2048, valid to 2053; it matched the published v6.3.0 APK on 2026-12-09) signs the GitHub and F-Droid APK and is never given to Play. It cannot be replaced: installs from those channels accept updates only from it. GitHub secrets are write-only, so keep an offline backup of both keystores and their passwords.
- Play and GitHub builds carry different certificates. Moving between them means uninstalling, which erases app data, so users export their settings first.
- The F-Droid recipe (`docs/fdroid/com.parem.launcher.yml`) names the release certificate in `AllowedAPKSigningKeys`.
- Android developer verification ties `com.parem.launcher` to signing keys. Register both certificates: the release key's and Play's, from the Play App Signing page.

## Known issues / debt

- A failed weather fetch shows no indicator, by design. The temperature dims at 3-24 h old and disappears after 24 h (`helper/WeatherStaleness`, drawn by `ui/home/HomeClockController`).
- Gesture letters and swipes share one touch stream. `HomeGesturesController.forwardToLetterOverlay` withholds a stroke from the swipe listener once the overlay starts capturing; a fast stroke before that point may still count as a swipe. Not checked on a device.
