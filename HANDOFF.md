# Parem Launcher — Handoff

Current state only. History is `git log`, `CHANGELOG.md` and the tag
`archive/docs-2026-12-09`. Work queue: `docs/ROADMAP.md`.
Rules: `AGENTS.md`. Code map and traps: `ARCHITECTURE.md`.

**Last updated:** 2026-12-15 — latest handoff date

## Phase

v6.3.1 (versionCode 113) is the latest published release. The next update
goes directly to the Rust launcher for both GitHub and Google Play. Patric
handles the [device pass](docs/RELEASE_CHECKLIST.md), merges and release
tag. See [the roadmap](docs/ROADMAP.md) for open M7 work and owner decisions.

## What exists

Parem began as an Olauncher fork. The Rust launcher implements the single
Home screen with up to eight slots, folders and widgets, the drawer and
omnibox, gestures, setup, settings, Focus, limits, screen time, quiet
notifications, weather and wallpaper. Full also offers on-device grayscale
setup. Keep the existing overflow notice when Home runs out of space.

Build release candidates from `:rust-launcher`. Use the
[build guide](rust-launcher/README.md) to choose between matching Android IDs
and separate Cargo test installs. The Kotlin launcher that shipped up to v6.3.1
is on the `release/6.3` branch, kept for a hotfix release only. Earlier handoff
entries describe their own point in time.

Everything below is generated from `docs/handoff/` by
`node scripts/build-handoff.mjs`. Do not edit it by hand — add a fragment
instead. A milestone whose roadmap packages are all done is shown as one line
per package; the rest of each of those fragments is still in
`docs/handoff/<WP-id>.md`.

<!-- handoff:begin -->

- **M7-WP8 (PR #113):** Finished documentation is out of the tree: the M0–M6 roadmap sections with their 146 handoff fragments, and 42 design proposals, UX reviews, plans, audits and records; all of it is under the tag `archive/docs-2026-12-09`.
  Contract: closing a milestone means tagging the commit and deleting its roadmap rows and fragments in one PR (`docs/handoff/README.md`); the generator accepts an empty fragment set and then leaves the date stamp alone.
  Read an archived file with `git show archive/docs-2026-12-09:<path>`; no live file links into the removed paths.
  Not verified: nothing on a device; the open items lifted into M7 were taken from the archived audits and only spot-checked against the code.
  Easy to get wrong: a fragment whose roadmap row is gone makes the generator treat its milestone as open and print it in full, so remove rows and fragments together.
- **M7-WP10 (PR #115):** A new install that Android restored from a cloud backup starts at Large text, like any fresh install: `Prefs.initializeTextSize` ignores device-only keys when it decides whether the store is fresh.
  Contract: a store whose keys are all in `Prefs.deviceOnlyKeys` is a fresh install; any other key means an upgrade and Default. Code that runs before `MainActivity.attachBaseContext` on first launch may write device-only keys and nothing else.
  Not verified: the restore itself was never reproduced on a device. The bug was read from the code (`ParemBackupAgent.onRestoreFinished` writes `scheduledJobsStale`) and the fix is covered by `PrefsRoundTripTest.textSizeIsLargeWhenOnlyDeviceStateWasWritten`.
  Easy to get wrong: a key written early that is not device-only state brings the bug back; add such a key to `deviceOnlyKeys` or write it later.
- **M7-WP11 (PR #114):** The documents that stay were checked against the code and corrected: 34 Markdown files became 32, and `docs/design/DESIGN.md` went from 524 lines to 83.
  Contract: rules and check commands live once, in `AGENTS.md`; `CLAUDE.md`, `CONTRIBUTING.md`, the PR template and the roadmap point there. `ARCHITECTURE.md` holds the code map, conventions, traps, "Tracing the code" and Play signing. `DESIGN.md` describes the shipped app by heading, without section numbers, and code comments cite those headings.
  `ONBOARDING.md`, `docs/play/compliance.md` and `docs/play/signing.md` are removed and are under the tag `archive/docs-2026-12-09`. Why in-app pairing left the Play build, which older text cited from `compliance.md`, is now written into `docs/design/DECISIONS.md`.
  Not verified: nothing on a device. The Play upload key and the release certificate fingerprint in `ARCHITECTURE.md` come from the removed signing note and are an owner task to confirm. Line numbers in `docs/play/data-flows.md` were corrected only in the rows that changed.
  Easy to get wrong: a new rule goes into `AGENTS.md`, not into the files that point to it; `DESIGN.md` names exceptions where the code breaks a rule, so remove the exception when the code is fixed.
- **M7-WP12 (PR #115):** The setup guide names the Font setting in English and Estonian (the only two files with that string), and the Estonian store description says the interface is mostly Estonian.
  Same PR, no work package: `fastlane` now holds the feature graphic and six screenshots that the Play listing uses, in place of upstream's; the F-Droid recipe names the author (CHAIDLA) and the release certificate; `ARCHITECTURE.md` records that the upload key matched Play Console and the release certificate matched the published v6.3.0 APK on 2026-12-09.
  Not verified: no native speaker reviewed the Estonian wording. The Play Console listing was not changed, so its Estonian description still has the old sentence until it is pasted there.
  Easy to get wrong: Play and F-Droid read the same `fastlane` files, but Play only through a manual paste; a listing change is not live until that is done.
- **M7-WP13:** Five small things that make the repo easier to keep up by hand: a fragment's `pr:` is optional; the single-device inventory test names the line to add or remove; `handoff.yml` runs every harness test; comments state their reason instead of a ticket id; and the language rule is written down.
  Contract: English is the only complete language, and other locales never block a change (`AGENTS.md`, Code rules; `docs/design/DECISIONS.md`). A fragment without `pr:` yields a plain `**Done**` marker.
  Not verified: nothing on a device; the comment rewrites were checked against the code and the archived rows, not against behaviour.
  Easy to get wrong: a stale translation is worse than none, so when an English string changes meaning, delete that key from the other locales.
- **M7-WP14:** CI is 17 workflows, down from 22, and `master` is protected: a pull request needs `unit` and `smoke gate` green before it merges.
  Contract: `unit.yml` and `smoke.yml` start on every pull request and decide in their `changes` job whether code changed; a documentation-only change skips the heavy jobs, and a skipped job counts as passed. `smoke gate` is the one required name for the emulator run, because the legs have matrix names. A new required check must report on every pull request the same way; a `paths` filter on a required workflow leaves the pull request waiting forever.
  "Legacy text size device transfer", "Large text small phone capture" and the performance APK pair run by hand only; the first two are in `docs/RELEASE_CHECKLIST.md` for the release candidate.
  Not verified: the removed workflows' checks are gone, not moved: nothing now tests real picker routes at 2x font with a keyboard, and the v6.0.2 export fixture cannot be regenerated without Git history. Administrators can still merge past a red check.
  Easy to get wrong: renaming the `unit` job or the `smoke gate` job without updating the branch protection blocks every pull request.
- **M7-WP15:** About 500 lines are gone from the app and its tests with no change in behaviour: six reviewers each audited one area and only what they could prove dead or duplicated was cut.
  Contract: `Prefs` home-slot keys are still `APP_<field>_<slot>` and the widget height and provider strings are written in the same order as before; the instrumented helpers `resumedMain()`, `currentHomeFragment()`, `Prefs.skipFirstRun()`, `assumeEmulator()` and `waitUntil()` live in `TestHome.kt`, and a test whose setup differs from them keeps its own.
  Removed for good: the unused layout tokens (`home_keyline`, `row_padding_vertical`, `space_*`), four theme attributes nothing read, and the `swipe_up_for_apps` string no screen showed.
  Not verified: nothing was checked on a physical device; the proof is the unit suite, the pull request's emulator leg and the v5.5.1 upgrade test. The reviewers' larger findings (repeated settings rows and home slots in XML, the `Prefs` property boilerplate, the two swipe listeners) are not done and need a decision each.
- **M7-WP16:** Thirteen small defects that the six area reviews found are fixed; each has a line under Unreleased in `CHANGELOG.md`. A fourteenth, a lost count in `AppOpenCounter`, was not real: every caller runs on the main thread, so it needs no lock.
  Contract: an import no longer writes `LAUNCHER_RECREATE_TIMESTAMP` from the file, because the key is now in `exportExcludeKeys`, which also lists what an import keeps from the phone; old export files still validate it as a Long. `isDaySince` counts calendar days in the default zone. Weather replies are capped at 256 KiB. New strings exist in English only.
  Not verified: nothing ran on a physical device. Three checks are added to `docs/RELEASE_CHECKLIST.md`, "Never checked on a device": the gesture-letter remove button (it reaches into the row's padding with negative margins to get a 48dp target, and the row turns baseline alignment off so it keeps its height), widgets after a placement switch, and the app name in the launch gate for the clock and date shortcuts. A clock or calendar app that exists only in a work profile shows its package name there, as gesture letters already do.
  Easy to get wrong: the settings rows in drawer search are reset in `onStart`, not `onDestroyView`, because the usual way they go stale is a trip to the system permission screen with the drawer still open.
- **M7-WP17:** The cuts that needed a decision are in: about 1,250 fewer lines, most of them repeated layout XML and `Prefs` boilerplate.
  Contract: a settings row is `style="@style/SettingsRow"` with `SettingsRowTitle` and `SettingsRowValue` children, and a home slot is `style="@style/HomeAppSlot"`; a row that differs keeps the difference inline, and a row that lacks one of a style's attributes stays unstyled. A plain `Prefs` property is `by booleanPref(KEY, default)` (or `intPref`, `stringPref`, `nullableStringPref`) with the key written out; Long and Float properties stay hand-written because `PrefsRegistrationTest` finds them by their `getLong`/`getFloat` call. Each settings card populates the rows it handles clicks for. The weather sheet is `showWeatherSettings`, built on `BottomSheetMenu`.
  Verified by script: both layouts expand to the same attributes per element as before (only no-op `padding="0dp"` and `tools:` attributes dropped), and all 49 converted `Prefs` properties keep their key, type and default.
  Not verified: nothing ran on a physical device; seven checks are added to `docs/RELEASE_CHECKLIST.md`, "Never checked on a device". The weather sheet looks different on purpose (rounded sheet, drag handle).
  Left out after a closer read: the two Home swipe listeners stay separate until someone can test swipes on a phone; a shared failure-capture rule for device tests does not work, because a JUnit rule runs after the failing screen is gone; `AppOpenCounter` keeps its own parser, since the shared one splits a key containing `=` differently.
- **M7-WP18 (PR #125):** Full and Play share a Rust core for gestures, home, widgets, search, the omnibox, focus, screen time, weather rounding, import validation and notification policies.
  Android owns lifecycle, permissions, storage, text normalization, local time and platform actions. Existing preference formats and widget stage numbers are unchanged.
  Keep the array layouts and enum order in `NativeCore.kt` and `lib.rs` in sync. The bridge test compares the JNI types.
  Gradle needs rustup and the pinned NDK. Host JVM tests load the same crate and `NativeCoreTest` checks it on ART.
  Check ARM64 array calls when updating JNI bindings. The jni 0.22 bindings misread exception flags on the Android 16 ARM64 translation layer.
  All 15 native integration tests passed on an Android 15 ARM64 tablet in an isolated test package. The suite exercises all 90 JNI methods.
  The owner’s full device pass, production signing and an F-Droid build remain outstanding.
- **M7-WP19 (PR #126):** The opt-in launcher uses Rust for Home, search, settings, widgets, services and both editions. The regular release build still uses `:app`.
  Cargo builds side-by-side APKs. Use `-PrustLauncher` and qualified `:rust-launcher:` tasks for matching Android IDs, services, widget hosts and preferences.
  Android calls the small DEX adapters generated by Rust. Keep their JNI signatures, the service package filters and Play’s exclusion of Full setup together.
  Home stays on one page and retains the original overflow notice. Check filtered widget selection with the keyboard open and short screens with long labels.
  See `rust-launcher/README.md` for the build, update checks, performance results and UI differences. Test installs use local keys.
  Production signing, live wireless setup, OEM behavior and physical battery measurements remain with the owner’s device pass.
- **M7-WP20 (PR #127):** The next tag builds the Rust Full APK and Play bundle directly. The Kotlin comparison app still supplies the shared version and resources.
  Keep the same signing identity per channel. Package checks run before and after signing, and the two keys stay outside Gradle and Cargo.
  On Android 14 the direct update from v6.3.1 kept Home, a slot, a working widget, icons and timed Focus. Both scheduled jobs survived reboot without duplicate WorkManager jobs.
  Check the default and WorkManager scheduler namespaces when changing the migration. See the Rust build guide and the owner checklist for tests and release steps.
  Test keys cannot update published installs. Production signatures, live pairing, OEM checks and the unplugged battery pass remain open.
- **M7-WP21:** Responsive widgets can adjust their contents before the resize handle is released. Home lays out shortcuts and widgets together on every change.
  Provider previews use the latest height at most once every 100 ms. Release saves the final height. Cancellation restores the provider and the original layout.
  Android shares one widget callback for host 1024. An older activity stopping after Home starts must leave the new callback connected.
  Tested with the Android 14 emulator’s analog and digital clocks and an activity change from the app icon to Home. Third-party widgets and physical devices still need a pass.
- **M7-WP22:** The repository has no Kotlin app. `:rust-launcher` is the only app module and holds its own version and SDK settings (`rust-launcher/build.gradle`), Android-free algorithms (`src/core/`), translated strings and icons (`shared-res/`), Full overrides (`res-full/`) and the Gradle lock filter (`gradle/accessibility_service_config.xml`). v6.3.1's Kotlin source is on `release/6.3`, kept only for a hotfix.
  Contract: `unit` runs the harness and every Rust test; `smoke gate` runs `tests/android-smoke.mjs --resize` and the in-place update from a v6.3.1 build on one emulator. Both names stay, because branch protection requires them.
  Gone with the Kotlin app: its JVM and instrumented suites, the v5.5.1 upgrade, fixture and capture workflows, and the emulator performance gate. The Rust tests (360 Play, 372 Full, 11 generator) pass with the same counts as before.
  Not verified: nothing on a device. The first CI run is the first time the moved resources and the new `unit` and `smoke` jobs build and run on a clean runner.
  Easy to get wrong: the update test and the parity harness still build v6.3.1 from its commit, so keep `3d73308b` reachable; bump the version in `rust-launcher/build.gradle`, which `tests/check-package.mjs` reads.

<!-- handoff:end -->
