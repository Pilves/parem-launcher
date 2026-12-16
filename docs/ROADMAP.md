# Parem Launcher roadmap

Owner: Patric. Updated: 2026-12-16. Open work is M7, right after the hot files.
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
| `rust-launcher/build.gradle` | SDK levels, versionCode/versionName | Version bumps only in the release task |
| `CHANGELOG.md` | Every behaviour change adds a line | Append under `## [Unreleased]` only; rebase before the PR |
| `rust-launcher/shared-res/values/strings.xml`, `rust-launcher/res/values/strings.xml` | Every UI WP adds strings | Append at the end; English only is required (`AGENTS.md`, Code rules) |
| `rust-launcher/src/prefs.rs`, `rust-launcher/src/core/preferences.rs`, `rust-launcher/src/documents/settings.rs` | Settings and transfer compatibility with v6.3.1 | Keep key types and device-only exclusions in sync |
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

The Kotlin app left the tree in M7-WP22 (it is on `release/6.3`). Rows that
named only Kotlin code went with it: the upstream review (M7-WP1), the
performance packages (M7-WP3 to M7-WP5, whose findings were about Kotlin
code; measure the Rust build with `rust-launcher/tests/performance.md` and
open new rows from those numbers), the Full instrumented-suite split
(M7-WP6) and the response bounds (M7-WP7, which `network/http.rs` already
enforces with a byte limit per request).

| id | Outcome | Owns | Done |
|---|---|---|---|
| M7-WP8 | **Done** (PR #113). Remove finished documentation from the tree: closed milestones M0–M6 with their handoff fragments, and the finished design proposals, UX reviews, plans, audits and pre-roadmap tickets. Everything stays under the tag `archive/docs-2026-12-09` | `docs/ROADMAP.md`, `docs/handoff/`, `HANDOFF.md`, `docs/design/`, `docs/plans/`, `docs/audit/`, `docs/archive/`, one release record, `scripts/build-handoff.mjs` and its test, the lines that pointed at removed files | No live file points at a removed one; the generator runs with no fragments; warnings from the removed fragments that code and `ARCHITECTURE.md` did not already carry are kept; harness tests pass |
| M7-WP9 | **Done**. The scheduled theme switches on time. Only the theme job flips `APP_THEME`; when the activity resumes, `theme()` in `rust-launcher/src/network.rs` reads the stored value but does not check the schedule, so a switch waits for the job (the Kotlin app had the same delay, 2026-10-16 battery audit). Re-check the schedule when Home resumes; confirm the delay on a device first | `rust-launcher/src/network.rs` (`theme`), `rust-launcher/src/network/theme.rs`, tests | Opening Home after a scheduled time shows the right theme without waiting for the job; no extra wake-ups; a unit test for the decision |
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
| M7-WP22 | **Done**. Remove the Kotlin app from the tree at Patric's request. The Rust launcher takes its version, resources, shared algorithms and fixtures from `rust-launcher/`; the required checks run Rust; v6.3.1's Kotlin source stays on `release/6.3` | `app/` (removed), `rust-launcher/` build files, tool and tests, `settings.gradle`, `gradle/libs.versions.toml`, workflows and scripts that built or tested `:app`, documentation | `:app` is gone, both channels build, `unit` and `smoke gate` run the Rust tests and the v6.3.1 update on an emulator, and no live document points at a removed file |
| M7-WP23 | **Done**. Open the keyboard immediately on a swipe into drawer search when automatic opening is on | `rust-launcher/src/drawer.rs`, `rust-launcher/src/drawer/{input,keyboard,views}.rs`, `rust-launcher/src/ui.rs`, the keyboard handoff in `rust-launcher/src/lib.rs`, queued keyboard request in `rust-launcher/src/events.rs`, shared motion check in `rust-launcher/src/sheet.rs`, keyboard adapter and its tests in `rust-launcher/tools/src/`, JNI and Android smoke tests | The focused search field requests the keyboard before the list is built. The keyboard rises briefly when motion is enabled. Fast typing, Back, hardware keyboards and the off setting still work |
| M7-WP24 | **Done**. Make menu and picker motion immediate and keep every action visible from the first frame | `rust-launcher/res/anim/`, `rust-launcher/src/{sheet,settings,ui,ui/motion,home/trail}.rs`, shared motion timing in `rust-launcher/src/drawer/{keyboard,input}.rs`, motion tests and `docs/design/DESIGN.md` | Menus and pickers animate as a whole. Settings highlights, a released sheet drag and an unrecognized gesture settle quickly. Respect Android motion settings and e-ink |
| M7-WP25 | **Done**. Give widgets a dedicated scrollable space alongside the existing Home placements | Rust widgets, Home, navigation and settings, preference schema and import exclusions, English strings, Android smoke test and related docs | Existing widgets stay on Home. Users can add, resize, reorder and move widgets between destinations without rebinding. Both horizontal swipe actions can open Widget space. |
| M7-WP26 | **Done**. Harden v7 before the production re-application: fix the four regressions that an audit of the Rust port against v6.3.1 confirmed (Back with a query, the Focus message for web opens, a widget add stuck on a mismatched result ID, the e-ink theme fallback), keep weather and daily wallpaper per device (G13), disclose daily wallpaper before it turns on (G2), only fetch wallpaper images from the listed hosts, show licences and third-party notices, and drop machine-translated German consent text | `rust-launcher/src/{lib,drawer,calm,widgets,bridge,prefs,network}.rs`, `rust-launcher/src/{apps/intents,network/http,network/wallpaper,ui/style,settings/table,settings/actions}.rs`, `rust-launcher/third-party-notices.txt`, `rust-launcher/tests/notices*.mjs`, English and German strings, `docs/play/{data-flows,listing}.md` | Each change has a changelog line; the notices test fails when `Cargo.lock` and the notices disagree; `unit`, `smoke gate` and launcher CI green |
| M7-WP27 | **Done**. Validate Widget space together with the v7 hardening changes and compare the Rust and Kotlin launchers | Validation notes, release status in the handoff, this queue and data-flow notes | Reproducible emulator evidence covers API 34–36, performance, widget setup, layout and accessibility. Remaining device checks are explicit. |
| M7-WP28 | **Done**. Simplify launcher menus and Settings after owner design approval | Launcher views, navigation, strings, checks and guidance | Every Settings destination stays reachable, menus offer one to three actions and Widget space opens without a visible heading. |
| M7-WP29 | **Done**. Refresh the English launch copy and media for Widget space and the new menus | English Play listing and images, Play notes, social cards and video, README and its images, web landing page and preview assets | Real Play screens, matching captions and alt text, accurate launch copy for each channel |
| M7-WP30 | **Done**. Flatten Settings to two levels after owner approval: seven topics with a hint each, every setting two taps from the root | `rust-launcher/src/settings/navigation.rs`, `rust-launcher/src/{settings,sheet}.rs`, `rust-launcher/src/services/lock.rs`, English strings and stale translations, Android smoke, parity and release smoke tests, design and release docs | Every row and special entry appears once on its topic page, the root shows each topic's hint, and in-app path copy names the new topics. |

**Waiting on a device or a decision** (no id, so `claim-wp.sh next` skips them)
- On the Android 15 device that lacked generated widget previews, compare one-time binding consent with persistent consent. [API 35 emulator results](validation-2026-12-16.md) show that the grant matters. Do not prompt users for extra access to get a preview.
- Incremental screen-time scan (PERF-4b; **design first** if it is built): each refresh replays today's usage events from the start of the day, and the fix would query only the events since the last committed point. Gate set 2026-11-16: time the scan on the Tab S8 after a full day of use. Under 30 ms off the main thread with no limited-app tap visibly waiting, it is closed unbuilt. The `ParemUsageScan` log line that M6-WP74 added for this was removed in #103, so the measurement needs it back first. The Rust implementation is in `rust-launcher/src/calm/usage.rs` with Android-free replay in `rust-launcher/src/core/usage.rs`.
- Drawer first-keystroke rebind (PERF-1 item 8): the range-update fix was tried and reverted in #81. Decide after the tablet typing measurement.
- Queued on 2026-11-14 and not re-checked since: the remaining copy cuts, the Quiet consent layout and the daily wallpaper overlay proposal. Patric picks which become packages.
- PAREM-107: the device repro of gesture-letter against swipe conflicts was never recorded.
- Home has no tablet keyline. The unused `home_keyline` token was deleted with the other dead layout tokens (M7-WP15); decide whether Home should sit on a wider keyline on tablets, and if so add it where it is used (`docs/design/DESIGN.md`, Space and qualifiers).
- Check e-ink feedback on hardware. Rust uses the same outline on settings and sheet rows.
- Decide whether to translate the English-only policy (G12). See [the data-flow audit](play/data-flows.md#6-gaps-and-suggested-changes) for other open items. Update the public policy at release for the new device transfer and import behaviour.
- Whether limits, the Focus allow-list and renames should be per profile, and how to tell same-name apps apart. Limits use the package name in `rust-launcher/src/calm/limits.rs`.

**Deferred** (no id; give one a new M7 id when it is taken up)
- Store screenshot automation (was M4-WP10; proposed drop). The listing text and seven hand-made screenshots exist (`docs/play/listing.md`, "Graphics"). The original outcome was scripted screenshots (fastlane screengrab on an emulator) of home, omnibox, the Calm-phone features and screen time, with one command regenerating them all. Do not build it without a fresh need.
- In-app adb pairing in the `play` build (was M4-WP65; **design first**). Play pairing is disabled. Bringing it back means re-evaluating the reason it was removed (an app that grants itself `WRITE_SECURE_SETTINGS` through an embedded adb client risks a Play Malware finding for Elevated Privilege Abuse; `docs/design/DECISIONS.md`) against Key Mapper's precedent and the policy text current at the time, and first checking the TLS trust in `rust-launcher/src/pairing/` (the Kotlin `WirelessAdb.kt` accepted any non-empty certificate chain). Patric signs off before any Play upload carries pairing.
- targetSdk 37: Play requires it for updates from August 2027; `rust-launcher/build.gradle` targets 36.
- Table-top posture on foldables, deferred from 6.0 (`docs/design/DECISIONS.md`).
- v7 direction: the October 2026 planning notes (`docs/design/v7/` under the archive tag) are not promoted to this queue. The items from them that were still open are in the lists above.

**Owner tasks**
- Close GitHub issue #106 (custom font), which v6.3.0 answers.
- Apply for Play production access once the closed-test requirement (12 testers opted in for 14 days) is met.
- Device checks still open in `docs/RELEASE_CHECKLIST.md`, including the WebUSB grant page on a real phone over USB and its "Never checked on a device" list.
- The 18 machine-drafted translations of the Quiet access disclosure (M6-WP28) have had no native review. It is consent text: get them reviewed, or remove them so those languages show the English.
- IzzyOnDroid listing request, carried over from M4. F-Droid is no longer planned; its draft recipe and notes (still for Kotlin v6.3.0) were removed on 2026-12-16: `git show a019005e10:docs/fdroid/README.md`.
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

- **Upstream Olauncher review**, retired 2026-12-15 (M7-WP22): Olauncher is
  Kotlin and Parem is now Rust, so commits no longer port. An upstream idea
  worth having becomes a proposal for Patric.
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
