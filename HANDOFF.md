# Parem Launcher — Handoff

Current state only. History is `git log`, `CHANGELOG.md` and the tag
`archive/docs-2026-12-09`. Work queue: `docs/ROADMAP.md`.
Rules: `AGENTS.md`. Code map and traps: `ARCHITECTURE.md`.

**Last updated:** 2026-12-16 — latest handoff date

## Phase

The latest [GitHub release](https://github.com/Pilves/parem-launcher/releases/tag/v7.0.1)
is v7.0.1 (versionCode 116). Both editions use Rust. The hardening changes
and Widget space are unreleased. Patric handles the
[device pass](docs/RELEASE_CHECKLIST.md), merges and release tag. Update
the public privacy page when the new transfer behaviour ships. See the
[validation notes](docs/validation-2026-12-16.md) for emulator coverage
and the [roadmap](docs/ROADMAP.md) for open work.

## What exists

Parem began as an Olauncher fork. The Rust launcher implements the single
Home screen with up to eight slots, folders and widgets, a separate
Widget space, the drawer and omnibox, gestures, setup, settings, Focus,
limits, screen time, quiet notifications, weather and wallpaper. Full also offers on-device grayscale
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
- **M7-WP9:** Home checks the light and dark schedule on first draw and on return, even if Android has delayed the theme job.
- **M7-WP10 (PR #115):** A new install that Android restored from a cloud backup starts at Large text, like any fresh install: `Prefs.initializeTextSize` ignores device-only keys when it decides whether the store is fresh.
- **M7-WP11 (PR #114):** The documents that stay were checked against the code and corrected: 34 Markdown files became 32, and `docs/design/DESIGN.md` went from 524 lines to 83.
- **M7-WP12 (PR #115):** The setup guide names the Font setting in English and Estonian (the only two files with that string), and the Estonian store description says the interface is mostly Estonian.
- **M7-WP13:** Five small things that make the repo easier to keep up by hand: a fragment's `pr:` is optional; the single-device inventory test names the line to add or remove; `handoff.yml` runs every harness test; comments state their reason instead of a ticket id; and the language rule is written down.
- **M7-WP14:** CI is 17 workflows, down from 22, and `master` is protected: a pull request needs `unit` and `smoke gate` green before it merges.
- **M7-WP15:** About 500 lines are gone from the app and its tests with no change in behaviour: six reviewers each audited one area and only what they could prove dead or duplicated was cut.
- **M7-WP16:** Thirteen small defects that the six area reviews found are fixed; each has a line under Unreleased in `CHANGELOG.md`. A fourteenth, a lost count in `AppOpenCounter`, was not real: every caller runs on the main thread, so it needs no lock.
- **M7-WP17:** The cuts that needed a decision are in: about 1,250 fewer lines, most of them repeated layout XML and `Prefs` boilerplate.
- **M7-WP18 (PR #125):** Full and Play share a Rust core for gestures, home, widgets, search, the omnibox, focus, screen time, weather rounding, import validation and notification policies.
- **M7-WP19 (PR #126):** The opt-in launcher uses Rust for Home, search, settings, widgets, services and both editions. The regular release build still uses `:app`.
- **M7-WP20 (PR #127):** The next tag builds the Rust Full APK and Play bundle directly. The Kotlin comparison app still supplies the shared version and resources.
- **M7-WP21:** Responsive widgets can adjust their contents before the resize handle is released. Home lays out shortcuts and widgets together on every change.
- **M7-WP22:** The repository has no Kotlin app. `:rust-launcher` is the only app module and holds its own version and SDK settings (`rust-launcher/build.gradle`), Android-free algorithms (`src/core/`), translated strings and icons (`shared-res/`), Full overrides (`res-full/`) and the Gradle lock filter (`gradle/accessibility_service_config.xml`). v6.3.1's Kotlin source is on `release/6.3`, kept only for a hotfix.
- **M7-WP23 (PR #135):** Swiping up focuses drawer search immediately. Normal swipes start the keyboard before building the app list.
- **M7-WP24 (PR #137):** Menus show every action at once. The entire window slides and fades, including the first six rows that used to appear in sequence.
- **M7-WP25 (PR #146):** Widget space opens from the Home menu, accessibility actions or an optional horizontal swipe. Existing widgets stay on Home until moved.
- **M7-WP26:** Eight Opus area audits compared the Rust launcher with v6.3.1's Kotlin and found no crash, data-loss or main-thread defect. The four low regressions they confirmed are fixed here.
- **M7-WP27:** The validation notes in `docs/validation-2026-12-16.md` record emulator checks on Android 14–16 and a Kotlin versus Rust comparison. The GitHub release is v7.0.1.
- **M7-WP28:** Home offers Widgets, Focus and Settings. Edit shortcuts on Home and manage installed apps in the drawer.
- **M7-WP29:** The English Play listing, website, README and social campaign show the short Home list and separate Widget space.
- **M7-WP30:** Settings has two levels: the root lists seven topics (Home screen, Appearance, Gestures, App list & search, Calm, Backup & Android, About Parem Launcher), each with a muted one-line hint, and every row sits directly on its topic page.

<!-- handoff:end -->
