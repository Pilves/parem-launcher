# Parem Launcher — Handoff

Current state only. History is `git log`, `CHANGELOG.md` and the tag
`archive/docs-2026-12-09`. Work queue: `docs/ROADMAP.md`.
Rules: `AGENTS.md`. Code map and traps: `ARCHITECTURE.md`.

**Last updated:** 2026-12-09 — latest handoff date

## Phase

v6.3.0 (versionCode 112, the Font choice) is the latest release, tagged and
public on GitHub on 2026-12-09. v6.2.2 (versionCode 111) went to Play closed
testing on 2026-12-08; the Play state of 6.3.0 is not recorded here.
M0–M6 are closed. Open work is M7 in `docs/ROADMAP.md`: an upstream review,
the translation follow-up, the unstarted performance packages, one CI step and
one hardening fix. Design gates and owner tasks are listed there; the product
owner handles device checks and merges.

## What exists

Before the roadmap existed, and owned by no work package: an Olauncher fork
(`upstream` remote, last port `bec09c7`) with the omnibox (fuzzy search, calc,
unit conversion, dial, web, opt-in contact search behind READ_CONTACTS),
8 home slots with folders and home-screen widgets (tablet landscape: widgets
in a right-hand column), gesture letters, double-tap lock via the
accessibility service (trap #1), screen time from a hand-rolled UsageEvents
aggregator with app limits and focus mode, weather from Open-Meteo with
staleness dimming, one bottom-sheet language (`ui/BottomSheetMenu`), settings
split into per-section cards (`ui/settings/`), HomeFragment split into slot,
gesture and clock controllers (`ui/home/`), package-change-stamped app-list
and icon caches, settings export/import, and a JVM test suite for the pure
logic in `helper/`. Releases: tag `v*` → CI signs and publishes the APK.

Everything below is generated from `docs/handoff/` by
`node scripts/build-handoff.mjs`. Do not edit it by hand — add a fragment
instead. A milestone whose roadmap packages are all done is shown as one line
per package; the rest of each of those fragments is still in
`docs/handoff/<WP-id>.md`.

<!-- handoff:begin -->

- **M7-WP8 (PR #0):** Finished documentation is out of the tree: the M0–M6 roadmap sections with their 146 handoff fragments, and 42 design proposals, UX reviews, plans, audits and records; all of it is under the tag `archive/docs-2026-12-09`.
  Contract: closing a milestone means tagging the commit and deleting its roadmap rows and fragments in one PR (`docs/handoff/README.md`); the generator accepts an empty fragment set and then leaves the date stamp alone.
  Read an archived file with `git show archive/docs-2026-12-09:<path>`; no live file links into the removed paths.
  Not verified: nothing on a device; the open items lifted into M7 were taken from the archived audits and only spot-checked against the code.
  Easy to get wrong: a fragment whose roadmap row is gone makes the generator treat its milestone as open and print it in full, so remove rows and fragments together.

<!-- handoff:end -->
