# Parem Launcher — Agent Instructions

Parem is a minimal Android launcher forked from Olauncher. The release
launcher lives in `rust-launcher/`. Rust owns the app logic and uses
Android views, services and SharedPreferences. The Kotlin comparison app
in `:app` shares resources and Android-free Rust algorithms. No backend.

Read [HANDOFF.md](HANDOFF.md) first. Use [the roadmap](docs/ROADMAP.md)
for work packages and [ARCHITECTURE.md](ARCHITECTURE.md) for conventions.
Read its "Traps" section before touching Home, widgets or the lock path.

## Agent workflow (mandatory)

1. Read `HANDOFF.md`, then take your work package from `docs/ROADMAP.md` (or the task Patric gave you). Touch only the files it owns; hot files are listed there.
   **Claim it before you touch anything:** `scripts/claim-wp.sh next` (or `scripts/claim-wp.sh claim <id>` for a specific one; `scripts/claim-wp.sh list` shows what is taken). Other sessions work in this repo at the same time and the claim is the only thing that stops two of them building the same package. If the claim is refused, take the next unclaimed id and say so in your report. Release it with `scripts/claim-wp.sh release <id>` when the PR lands or you abandon the work.
2. Do that task and nothing else. Surgical scope only. Branch from `master` as `<type>/<slug>` (`fix/…`, `feat/…`, `chore/…`, `ci/…`). Packages marked **design first** stop at a written proposal until Patric signs off.
3. Run the checks below. All must exit 0.
4. Write the handoff in the PR body using `.github/PULL_REQUEST_TEMPLATE.md`: concern, files owned, check output, what was and was not verified.
   **If the PR closes a work package it must also add one fragment, `docs/handoff/<WP-id>.md`** — front matter (`wp`, `date`, and `pr` if the number is known) and 3–8 lines: what now exists, the frozen contract, what was not verified, what is easy to get wrong. Format: `docs/handoff/README.md`. Never manually edit `HANDOFF.md` between its `handoff:begin` / `handoff:end` markers or flip a row in `docs/ROADMAP.md`. Run `node scripts/build-handoff.mjs` and commit both generated files with the fragment. `.github/workflows/handoff.yml` fails the PR if the output is stale.
5. Commits: plain imperative mood ("remove the cap", not "removed"), no conventional-commit prefix, no signature or co-author line.
6. Report back: commit hash + one line on what happened. If blocked, stop and report — don't invent scope.

## Checks

From the root, run the repository harness, comparison builds and JVM tests,
then build both editions of the Rust launcher.

```sh
node --test scripts/*.test.mjs scripts/test-inventory/*.test.mjs
./gradlew compileFullDebugKotlin compilePlayDebugKotlin
./gradlew testFullDebugUnitTest testPlayDebugUnitTest
./gradlew assembleFullDebug assemblePlayDebug
./gradlew -PrustLauncher :rust-launcher:assembleFullDebug :rust-launcher:assemblePlayDebug
```

Run the [Rust launcher checks](rust-launcher/README.md#verify-the-build)
for both editions and the adapter generator. Verify the packages you build.
For changes to the shared Rust core, run its tests in `app/src/main/rust/`
as well.

```sh
cd app/src/main/rust
rustup component add clippy rustfmt
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

[Launcher CI](.github/workflows/rust-launcher.yml) checks the Rust app and
its Android packages. [Unit CI](.github/workflows/unit.yml) tests the shared
core and the Kotlin comparison app. On a machine that cannot build, push
the branch and read the CI result. Check Gradle's exit code directly.
A pipeline like `./gradlew … | tail` can hide failure. Both editions must
build. See `ARCHITECTURE.md`, Build & release.

## Code rules

- Keep new parsers, matchers and calculators Android-free and add unit tests.
  Place shared algorithms in `app/src/main/rust/src/`, launcher-specific logic
  with its Rust feature and comparison-only Kotlin helpers in `helper/`.
- Follow `ARCHITECTURE.md`, Conventions for sheets, launching, storage and
  callbacks. Check the import schema, numeric types and device-only key
  lists in both implementations when changing stored preferences.
- Put shared user-facing text in `app/src/main/res/values/strings.xml`.
  Rust-specific strings live in `rust-launcher/res/values/`. Preserve format
  arguments and Full overrides. Mark truly non-translatable values
  `translatable="false"`.
- English is the only language kept complete. Other locales are community
  translations and never block a change. Do not add machine translations.
  When an English string changes meaning, delete that key from the other
  locales so they fall back to English.
- Behaviour changes add a line under `## [Unreleased]` in `CHANGELOG.md`.

## Release

Tagging is an owner task: agents prepare, Patric tags after the device pass in
`docs/RELEASE_CHECKLIST.md`. Steps: `ARCHITECTURE.md`, Build & release.
Never commit keystores, credentials or `local.properties` values.
