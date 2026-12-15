# Parem Launcher — Claude Code Instructions

Read `HANDOFF.md` first, then `AGENTS.md` for the workflow and checks and
the "Traps" section of `ARCHITECTURE.md`. This file adds Claude Code guidance.

Work on the launcher in `rust-launcher/`. See the
[build guide](rust-launcher/README.md) for Gradle tasks and preview builds.
The Kotlin app that shipped up to v6.3.1 is on `release/6.3`.

## Propose first

After claiming a work package, propose the approach and its tradeoffs, then
wait for confirmation on anything non-trivial, and always for rows marked
**design first**.

## Skills

| Task | Skill |
|---|---|
| Over-engineering creep, adding abstractions, choosing a dep | `/ponytail` |
| Review changed code before declaring done | `/simplify` |
| Audit whole codebase for bloat | `/ponytail-audit` |
