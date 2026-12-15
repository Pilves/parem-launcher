# Parem Launcher roadmap

Owner: Patric. Updated: 2026-12-15. Open work is M7, right after the hot files.
Current state: `HANDOFF.md`. Rules: `AGENTS.md`. Code map and traps:
`ARCHITECTURE.md`. Who is on what: `scripts/claim-wp.sh list`.
Tickets before this roadmap (PAREM-101…122) and everything else removed from
the tree are under the tag `archive/docs-2026-12-09` (see Closed milestones).

This file is the work queue. Every row with an id is a **work package (WP)**:
one outcome, one contributor, one branch, one PR.
Packages inside a milestone are disjoint by file unless the row says otherwise.

**Owner tasks** are listed under each milestone without an id, on purpose:
`scripts/claim-wp.sh next` only walks id rows, so an agent can never claim
work that needs Patric's hands (a device, a store console, a decision).
Deferred work has no id for the same reason: `next` offers every id row that
is not Done.

## How to pick up work

The workflow and checks are in `AGENTS.md`. Specific to this file:

- `scripts/claim-wp.sh next` takes the first row here that is not Done and not
  claimed. A claim is a ref on `origin` called `claim/<id>`; the second
  contributor to push it is refused.
- Rows are in suggested priority order. If a row names a sequence, follow it.

### Hot files

| File | Why it conflicts | Rule |
|---|---|---|
| `app/build.gradle` | SDK levels, versionCode/versionName | Version bumps only in the release task |
| `CHANGELOG.md` | Every behaviour change adds a line | Append under `## [Unreleased]` only; rebase before the PR |
| `app/src/main/res/values/strings.xml` | Every UI WP adds strings | Append at the end; English only is required (`AGENTS.md`, Code rules) |
| `rust-launcher/src/prefs.rs`, `app/src/main/rust/src/preferences.rs`, `app/src/main/java/**/data/Prefs.kt` | Shared settings and transfer compatibility | Keep key types and device-only exclusions in sync |
| `AndroidManifest.xml` | Permissions, activities | Say why in the PR; permission changes need Patric's sign-off |
| `ARCHITECTURE.md` | Code map, traps, known issues | Edit only the lines your WP changed the truth of |
| `HANDOFF.md`, this file's Done markers | Generated | `node scripts/build-handoff.mjs`; never hand-edit between the markers |

---

## M7 — open work after v6.3.0

Opened 2026-12-09 from what was still open when M6 closed: the unstarted parts
of the 2026-11-16 performance audit, the last step of the CI plan and one
hardening leftover. That audit and
the CI plan are Patric's working notes and are not in this repository, so each
row carries what it needs. The order is a suggested priority; rows are independent unless one
names a sequence. Several findings were written weeks ago, so re-check each
against the current code before building. A row says which ones were confirmed
at `0625d6c6`.

The next release uses `:rust-launcher` directly. M7-WP3 through M7-WP5
name files and measurements from the Kotlin comparison app. Recheck each
finding against the Rust implementation and the release measurements
before scheduling changes. Keep the older results for comparison.

| id | Outcome | Owns | Done |
|---|---|---|---|
| M7-WP1 | Upstream Olauncher review since `66712f7` (last reviewed 2026-10-03, due about monthly): `git fetch upstream`, a verdict per commit, port fixes only. Features become proposals for Patric, never ports. Also give a verdict on open upstream PR #761: keyboards that report no language bypass the drawer's typing guard, and `isCjkKeyboard` in `ui/AppDrawerFragment.kt` still treats a missing language as non-CJK | Review notes in the PR; each accepted fix becomes an `M7-WP1a`, `M7-WP1b`, … row; the log line under Recurring | Every upstream commit since `66712f7` has a verdict; the log line is added |
| M7-WP3 | Home populate does less work (2026-11-16 performance audit, PERF-3). Findings: an empty slot goes through the installed-app lookup and two prefs writes on every populate; the first frame lays out with placeholder padding and the fitting pass then moves the rows; populate and the date redraw run several times per Home rebuild, and each redraw builds a new date formatter; the torch callback is registered on every Home view creation, whether or not a torch gesture is mapped; `AppCompatDelegate.setDefaultNightMode` is set in `MainActivity` after the context is built. The last two were confirmed at `0625d6c6` | `ui/home/HomeSlotsController.kt`, `ui/HomeFragment.kt`, `ui/home/HomeClockController.kt`, `ui/home/HomeGesturesController.kt` (torch registration only), `MainActivity.kt` and `ParemApp.kt` (night mode only) | Each finding is fixed or dropped with a reason; no behaviour change; JVM tests for any extracted logic; traps #1 and #2 untouched; the tablet before/after is listed as not verified |
| M7-WP4 | Icon-pack work off the main thread (PERF-6; only with icons on, which is off by default). M6-WP83 already evicts only the changed apps' icons and keeps the pack caches unless a pack changed (`IconCachePolicy`). Left from the audit: the pack's `appfilter.xml` map is parsed on the calling thread, which on the next Home resume is the main thread inside `setHomeAppText`, and missing slot icons load there too. Drawer rows also load their icon on the main thread at bind (`ui/AppDrawerAdapter.kt`) | `helper/IconPackManager.kt`, the icon path in `ui/home/HomeSlotsController.kt` and in `ui/AppDrawerAdapter.kt`, tests | Pack parsing and slot icon loads run off the main thread, with a stamp and pack check so a stale result is never shown; trap #5 respected; drawer rows no longer load icons on the main thread at bind; the device check with an icon pack is listed as not verified. Sequence: after M7-WP3, which shares `HomeSlotsController.kt` |
| M7-WP5 | Rendering polish (PERF-7), small independent items: full-screen fragment fades animate alpha without a hardware layer; the landscape Home root animates every rebuild through `animateLayoutChanges` (confirmed at `0625d6c6`); the screen-time graph, quiet list, limits sheet and widget picker resolve icons, labels or previews on the main thread; Settings repeats its bind-time populate on resume | `ui/BaseFragment.kt` and `res/animator/fade_*.xml`, `layout-land/fragment_home.xml`, `ui/ScreenTimeGraphDialog.kt`, `ui/QuietListSheet.kt`, `ui/ScreenTimeLimitDialog.kt`, the picker in `ui/HomeWidgetController.kt`, `ui/SettingsFragment.kt` and `ui/Motion.kt` | Each item is fixed or dropped with a reason; nothing looks different except smoother frames; `skipAnimations()` still gates all motion |
| M7-WP6 | **Design first** (one paragraph). Run the Full flavour's instrumented suite only for tests that touch flavour-specific code (`app/src/full`, `app/src/play`, `ChannelFeatures`, grayscale pairing, consent strings with Full overrides); everything else runs in Play only. This is the last step of the 2026-11-14 CI plan; one PR leg (#79), single-device tagging (M6-WP79) and an issue on a red master (#94) are done | `.github/workflows/smoke.yml`, `scripts/run-instrumented.sh`, `scripts/test-inventory/`, annotations in `app/src/androidTest/` | Patric approves the tagging rule first. Inventories per leg and flavour prove no test disappeared; master matrix time before and after is recorded |
| M7-WP7 | Bound the weather and currency responses. `WeatherManager` and `CurrencyRates` read the whole HTTP body with `readText()` (confirmed at `0625d6c6`); the wallpaper paths already stop at a byte limit through `readAtMost` in `helper/WallpaperUtils.kt`. Reuse it | `helper/WeatherManager.kt`, `helper/CurrencyRates.kt`, tests | An oversized response is rejected and the cached value is kept; a JVM test covers the limit |
| M7-WP8 | **Done** (PR #113). Remove finished documentation from the tree: closed milestones M0–M6 with their handoff fragments, and the finished design proposals, UX reviews, plans, audits and pre-roadmap tickets. Everything stays under the tag `archive/docs-2026-12-09` | `docs/ROADMAP.md`, `docs/handoff/`, `HANDOFF.md`, `docs/design/`, `docs/plans/`, `docs/audit/`, `docs/archive/`, one release record, `scripts/build-handoff.mjs` and its test, the lines that pointed at removed files | No live file points at a removed one; the generator runs with no fragments; warnings from the removed fragments that code and `ARCHITECTURE.md` did not already carry are kept; harness tests pass |
| M7-WP9 | The scheduled theme switches on time. After the mode is set, only the periodic `ThemeScheduleWorker` re-applies the schedule, so a switch can be up to 3 h late (2026-10-16 battery audit). Re-check when Home resumes | `helper/ThemeScheduleManager.kt`, `helper/ThemeScheduleWorker.kt`, the Home resume path in `MainActivity.kt`, tests | Opening Home after a scheduled time shows the right theme without waiting for the worker; no extra wake-ups; JVM test for the decision |
| M7-WP10 | **Done** (PR #115). A cloud restore keeps the Large text default. `ParemBackupAgent.onRestoreFinished` writes `scheduledJobsStale` into the main prefs, which a cloud backup does not carry, so `Prefs.initializeTextSize` no longer sees an empty store and picks Default where a fresh install gets Large (found in review 2026-12-09, not reproduced on a device). Treat a store that holds only device-only keys as fresh | `data/Prefs.kt` (`initializeTextSize`), `PrefsRoundTripTest` or a JVM test | A store holding only device-only keys initialises to Large; an upgrade with real settings still gets Default; existing explicit choices are untouched |
| M7-WP11 | **Done** (PR #114). The documents that stay say what is true. Rules and check commands live once, in `AGENTS.md`; `ONBOARDING.md` is folded into `ARCHITECTURE.md` ("Tracing the code"); `docs/design/DESIGN.md` is rewritten from the shipped resources; the Play notes keep only what the next listing change needs; `docs/play/compliance.md` and `docs/play/signing.md` are removed (the tag `archive/docs-2026-12-09` has them) | Every Markdown file outside `docs/handoff/` and `docs/releases/`, comments that cite them | No document names a file, section, setting or host that does not exist; each statement checked against the code by the pass that wrote it |
| M7-WP12 | **Done** (PR #115). User-facing text that is no longer true. `onboarding_guide_appearance_body` still says "bold font", a setting #109 replaced with Font (English and the two locales that translate it). `fastlane/metadata/android/et/full_description.txt` says the interface is in English, while `values-et` translates most of it. Patric approves the Estonian wording, since the listing is public | That string key in `res/values*/strings.xml`, the Estonian `full_description.txt`, `CHANGELOG.md` | The onboarding guide names the Font setting in every locale that has the key; the Estonian listing no longer says the interface is English |
| M7-WP13 | **Done**. Smaller things that make the repo easier to keep up by hand. A fragment's `pr:` is optional, so a package no longer needs a second commit for its number. The single-device inventory test says which line to add or remove. `handoff.yml` runs the same harness tests as `unit.yml`. Comments state their reason instead of citing a ticket id. The translation rule is written down: English is complete, other locales are community (`docs/design/DECISIONS.md`); the open locale package (was M7-WP2) and its two fallback lists are dropped | `scripts/build-handoff.mjs` and its test, `scripts/test-inventory/check.test.mjs`, `.github/workflows/handoff.yml`, comments under `app/`, `scripts/` and `.github/`, `AGENTS.md`, `CONTRIBUTING.md`, the PR template | A fragment without `pr:` generates; no comment under `app/`, `scripts/` or `.github/` needs the archive tag to be understood |
| M7-WP14 | **Done**. CI one person can keep up, and checks that block a merge. Five one-off workflows are removed with their scripts and capture-only tests (picker captures, the released-export capture, two motion comparisons, the performance investigation), and the pause-film job leaves `smoke.yml`. The device-transfer proof, the large-text capture and the performance APK pair run by hand only. `unit` and `smoke gate` are required on `master`; documentation-only pull requests skip the heavy jobs inside the workflow, so the required checks still report | `.github/workflows/`, `scripts/`, three capture-only test classes, the branch protection setting | 17 workflows; a pull request cannot merge with `unit` or `smoke gate` red; a documentation-only pull request is still mergeable within a minute |
| M7-WP15 | **Done**. Cut what six area reviews proved dead or duplicated, with no change in behaviour: unused functions, parameters, defaults, view ids, theme attributes and dimens; null checks on views that always exist; a string no screen shows; shared helpers for setup the device tests repeated; shorter forms of the home-slot and widget accessors in `Prefs` with the same stored keys and values | `app/src/` (main, full, test, androidTest), the build files | About 500 fewer lines; every stored key, default and string a user sees is unchanged; `unit`, the smoke leg and `upgrade` green |
| M7-WP16 | **Done**. Fix thirteen defects the area reviews tripped over: a locale decimal comma in tiny unit conversions, stale settings rows in drawer search, the landscape 24-hour clock, English names in the launch gate for the clock and date shortcuts, the battery scale, a widget view leak on a placement switch, untranslatable text and a small unlabelled button in the gesture-letter sheet, missing e-ink row feedback in two sheets, an untied Focus days sheet, package names in the system log, the wallpaper day count across a clock change, a dead key in exports, and uncapped weather replies | The files of each defect; `CHANGELOG.md`; `values/strings.xml` (two English strings) | Each defect fixed with a line in the changelog; JVM tests for the two pure fixes; `unit`, the smoke leg and `upgrade` green |
| M7-WP17 | **Done**. Second lean round, the cuts that needed a decision: shared styles replace the 30 hand-repeated settings rows and the 16 home-slot views; `Prefs` properties become one-line delegates with the same keys, types and defaults; the weather sheet moves onto `BottomSheetMenu`; each settings card populates its own rows; `GestureLetterManager`, `FolderManager`, `AppLimitManager` and the drawer's tip handler lose their boilerplate; home-slot tags and `FirstHomeCaptureTest` go | `app/src/main` (Kotlin and layouts), `values/styles.xml`, androidTest helpers, `ARCHITECTURE.md`, `docs/design/DESIGN.md` | About 1,250 fewer lines; the settings and home layouts expand to the same attributes as before; stored keys and strings byte-identical; the only visible change is the weather sheet's shared look; `unit`, the smoke leg and `upgrade` green |
| M7-WP18 | **Done**. Move portable launcher logic to Rust at Patric’s request while keeping Android services, UI and stored data compatible | `app/src/main/rust`, Kotlin helpers and their gesture, drawer, settings, widget binding and widget preference callers, tests, Gradle and CI wiring, package checks and build documentation | Both channels package the Rust core on all four ABIs, existing behaviour tests pass and Android exercises the native calls |
| M7-WP19 | **Done**. Implement the launcher in Rust at Patric’s request, with Home, the drawer, widgets, services, setup, settings and both distribution channels | `rust-launcher/`, `settings.gradle`, `.github/workflows/rust-launcher.yml`, build and handoff documentation | Play and Full build for four ABIs without handwritten JVM app code, support a test upgrade, exercise the Android UI and compare performance with the current launcher |
| M7-WP20 | **Done**. Move the next Full and Play releases directly from v6.3.1 to the Rust launcher. Update the documentation, release checks and migration behaviour | Release and debug workflows, package and signing checks, upgrade, performance and release harnesses, scheduler migration, launch counts, crash disclosure, build and release documentation, site and listing accuracy | Both channels build from `:rust-launcher`, a test upgrade retains settings and replaces legacy jobs, and the owner can verify the candidate before tagging |
| M7-WP21 | **Done**. Keep responsive widgets up to date during a resize and when Android switches from the app icon to Home | `rust-launcher/src/widgets.rs`, `rust-launcher/src/widgets/views/resize.rs`, activity resume, widget checks and handoff | A responsive clock changes size before release. Cancelling restores it. A previous activity stopping leaves the current Home subscribed to widget updates |

**Waiting on a device or a decision** (no id, so `claim-wp.sh next` skips them)
- Generated widget previews do not show on a real Android 15 device (reported 2026-11-14, cause unknown). It needs a device repro before it can be a package.
- Incremental screen-time scan (PERF-4b; **design first** if it is built): each refresh replays today's usage events from the start of the day, and the fix would query only the events since the last committed point. Gate set 2026-11-16: time the scan on the Tab S8 after a full day of use. Under 30 ms off the main thread with no limited-app tap visibly waiting, it is closed unbuilt. The `ParemUsageScan` log line that M6-WP74 added for this was removed in #103, so the measurement needs it back first. `helper/usageStats/ForegroundSessions` (M6-WP83) already holds the event replay as Android-free code.
- Drawer first-keystroke rebind (PERF-1 item 8): the range-update fix was tried and reverted in #81. Decide after the tablet typing measurement.
- Queued on 2026-11-14 and not re-checked since: the remaining copy cuts, the Quiet consent layout and the daily wallpaper overlay proposal. Patric picks which become packages.
- An image-host allowlist for daily wallpaper and weather content (from the 6.0 hardening note): not decided.
- PAREM-107: the device repro of gesture-letter against swipe conflicts was never recorded.
- Home has no tablet keyline. The unused `home_keyline` token was deleted with the other dead layout tokens (M7-WP15); decide whether Home should sit on a wider keyline on tablets, and if so add it where it is used (`docs/design/DESIGN.md`, Space and qualifiers).
- Check e-ink feedback on hardware. Rust uses the same outline on settings and sheet rows. The old ripple discrepancy applies to the Kotlin comparison app.
- Privacy gaps still open in `docs/play/data-flows.md`: no in-app disclosure for daily wallpaper (G2), an English-only policy (G12), and weather and wallpaper switching back on after a restore or import (G13).
- A licence row in the app. The About row opens the repository and nothing shows the GPL notices (`docs/play/listing.md`, "GPL attribution").
- Whether limits, the Focus allow-list and renames should be per profile, and how to tell same-name apps apart. Limits use the package name in `rust-launcher/src/calm/limits.rs` and the comparison app’s `helper/AppLimitManager.kt`.

**Deferred** (no id; give one a new M7 id when it is taken up)
- Store screenshot automation (was M4-WP10; proposed drop). The listing text and six hand-made screenshots exist (`docs/play/listing.md`, "Graphics"). The original outcome was scripted screenshots (fastlane screengrab on an emulator) of home, omnibox, the Calm-phone features and screen time, with one command regenerating them all. Do not build it without a fresh need.
- In-app adb pairing in the `play` build (was M4-WP65; **design first**). Play pairing is disabled. Bringing it back means re-evaluating the reason it was removed (an app that grants itself `WRITE_SECURE_SETTINGS` through an embedded adb client risks a Play Malware finding for Elevated Privilege Abuse; `docs/design/DECISIONS.md`) against Key Mapper's precedent and the policy text current at the time, and first fixing the TLS trust manager in `app/src/full/java/.../helper/adb/WirelessAdb.kt`, which accepts any non-empty certificate chain (still true at `0625d6c6`). Patric signs off before any Play upload carries pairing.
- targetSdk 37: Play requires it for updates from August 2027; `app/build.gradle` targets 36.
- Table-top posture on foldables, deferred from 6.0 (`docs/design/DECISIONS.md`).
- v7 direction: the October 2026 planning notes (`docs/design/v7/` under the archive tag) are not promoted to this queue. The items from them that were still open are in the lists above.

**Owner tasks**
- Close GitHub issue #106 (custom font), which v6.3.0 answers.
- Apply for Play production access once the closed-test requirement (12 testers opted in for 14 days) is met.
- Tab S8 before/after measurements for the merged performance PRs (#80, #81, #83, #84), using the APK pair from `.github/workflows/perf-apks.yml` (M6-WP78).
- Device checks still open in `docs/RELEASE_CHECKLIST.md`, including the WebUSB grant page on a real phone over USB and its "Never checked on a device" list.
- The 18 machine-drafted translations of the Quiet access disclosure (M6-WP28) have had no native review. It is consent text: get them reviewed, or remove them so those languages show the English.
- IzzyOnDroid listing request and F-Droid submission, carried over from M4 (draft in `docs/fdroid/`).
- The German and Estonian listing text has no native review on record. The Estonian description in Play Console still says the interface is in English; paste the corrected `fastlane/metadata/android/et/full_description.txt` there.

---

## Closed milestones

M0–M6 (the agent harness, v5.7.0 to v6.0.0 and the v6.0.2 to v6.3.0 follow-ups)
are closed. Their rows, owner-task lists and handoff fragments were removed from
the tree on 2026-12-09 and are kept under the tag `archive/docs-2026-12-09`:
`git show archive/docs-2026-12-09:docs/ROADMAP.md`, and likewise
`docs/handoff/<WP-id>.md`. The same tag holds the finished design proposals,
UX reviews, plans, audits and pre-roadmap tickets that were removed with them
(`git ls-tree -r --name-only archive/docs-2026-12-09 docs/`). How to close a
milestone: `docs/handoff/README.md`.

**Launch quality bars** (Play vitals bad-behaviour lines are 1.09% crash / 0.47% ANR):
crash-free ≥ 99.8%, ANR < 0.2%, battery < 1%/day, APK < 10 MB, no RAM growth over 24 h.
Pricing: free, no ads, no accounts, donations only — the privacy story is the differentiator.

## Recurring (no id)

- **Upstream Olauncher review**, about monthly: `git fetch upstream`, verdict
  per commit since the last review, one WP row per pick. No blind merges.
  Log: 2026-07-03 (3 fixes ported, last port `bec09c7`), 2026-07-06 (nothing),
  2026-07-09 (4 skipped, upstream ViewPager restructure incompatible),
  2026-10-03 (M2-WP2, to upstream `66712f7`: 2 fixes ported — `7e69731`
  drawer stuck with animations off, `fc5b37f` LTPO e-ink false positive;
  `952d9e9` not needed, Parem applies text size on tap; planned: `33ea31e` →
  M3-WP6, `4c210da` → M3-WP5, `a9da9d4` → M3-WP7, `14b89e9` → M4-WP7,
  `2b117ed` → M2-WP1; skipped: `8bbea58` `e3fa863` `33e9b29` `51018c9`
  settings popup/dialog-blur rework, `bf7cda5` swipe-down removal, `9e26070`
  footer code Parem lacks, `c3ee696` README + `dependenciesInfo` (wanted
  before the IzzyOnDroid request, not a fix), version bumps, README,
  translations).
