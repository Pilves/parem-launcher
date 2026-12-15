# Contributing to Parem Launcher

Start with [Development](README.md#development) on Linux x86-64. Gradle
needs JDK 17 and `cargo` on its path. Restart Android Studio after changing
the path. The first build needs network access. The [Rust build guide](rust-launcher/README.md)
covers the SDK, host tests, standalone preview APKs and emulator checks.

Read [AGENTS.md](AGENTS.md) for work packages and required checks.
[ARCHITECTURE.md](ARCHITECTURE.md) maps screens to the code that runs them
and lists the traps around locking, widget IDs and app profiles.

## Where to make a change

- Start in `rust-launcher/src/` for the release app. Use `-PrustLauncher`
  and a qualified Gradle task such as `:rust-launcher:assemblePlayDebug`.
- Both launchers use Android-free algorithms from `app/src/main/rust/src/`,
  strings and resources from `app/src/main/res/` and Full overrides from
  `app/src/full/res/`. Check both implementations after changing a shared
  algorithm, resource or preference format.
- `:app` builds the Kotlin comparison app. Its JVM and instrumented tests
  exercise that implementation and the shared Rust core. Use the
  [parity harness](rust-launcher/tests/parity/README.md) to compare workflows
  with the Rust app on a disposable emulator.

## Verification

CI runs the instrumented tests on emulators. UI, accessibility, device
permissions and hardware-specific behaviour also need the device checks in
[docs/RELEASE_CHECKLIST.md](docs/RELEASE_CHECKLIST.md).

English is the only language kept complete. The other languages are community
translations: a translation change needs a review by a native speaker, and no
other change waits for one.
