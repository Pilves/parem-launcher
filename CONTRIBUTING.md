# Contributing to Parem Launcher

Start with [Development](README.md#development) on Linux x86-64. Gradle
needs JDK 17 and `cargo` on its path. Restart Android Studio after changing
the path. The first build needs network access. The [Rust build guide](rust-launcher/README.md)
covers the SDK, host tests, standalone preview APKs and emulator checks.

Read [AGENTS.md](AGENTS.md) for work packages and required checks.
[ARCHITECTURE.md](ARCHITECTURE.md) maps screens to the code that runs them
and lists the traps around locking, widget IDs and app profiles.

## Where to make a change

- Start in `rust-launcher/src/`. Build with a qualified Gradle task such as
  `:rust-launcher:assemblePlayDebug`.
- Android-free algorithms are in `rust-launcher/src/core/`, translated
  strings and launcher icons in `rust-launcher/shared-res/`, and Full
  overrides in `rust-launcher/res-full/`.
- The Kotlin app that shipped up to v6.3.1 is on the `release/6.3` branch.
  The [parity harness](rust-launcher/tests/parity/README.md) compares its
  workflows with the Rust app on a disposable emulator.

## Verification

CI runs the Rust tests on every pull request and an emulator smoke test,
including the update from v6.3.1. UI, accessibility, device
permissions and hardware-specific behaviour also need the device checks in
[docs/RELEASE_CHECKLIST.md](docs/RELEASE_CHECKLIST.md).

English is the only language kept complete. The other languages are community
translations: a translation change needs a review by a native speaker, and no
other change waits for one.
