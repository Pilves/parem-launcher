## Concern

One sentence: what this PR does and which roadmap work package it closes
(`docs/ROADMAP.md`, e.g. `M2-WP1`).

## Files owned

List the directories or files this PR was allowed to touch. If you changed a
hot file (`docs/ROADMAP.md`, Hot files), say why.

## Checks

Paste the final lines of each check in `AGENTS.md`, Checks, or link the CI
run. Exit 0 or it is not ready.

## Verified

- What was exercised beyond the suite (device, emulator, orientation, tablet).
- What was **not** verified. Be explicit; the next person plans around it.

## Checklist

- [ ] One concern only; diff touches only the files above
- [ ] Rebased on current `master`, no conflicts
- [ ] Traps in `ARCHITECTURE.md` checked
- [ ] New exported prefs registered in `Prefs`; export/import still round-trips
- [ ] New strings in `strings.xml`, in English; a string whose meaning changed is removed from the other locales (`AGENTS.md`, Code rules)
- [ ] Behaviour change → line under `## [Unreleased]` in `CHANGELOG.md`
- [ ] No keystores, secrets or `local.properties` values in the diff
- [ ] Closes a work package → `docs/handoff/<WP-id>.md` fragment added (`docs/handoff/README.md`); `node scripts/build-handoff.mjs` output committed without manual edits
