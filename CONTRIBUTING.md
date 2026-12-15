# Contributing to Parem Launcher

Building needs JDK 17, the Android SDK for API 36, NDK `29.0.14206865` and
[rustup](https://rustup.rs/) with `cargo` on the Gradle process's PATH. Restart
Android Studio after changing PATH. See [Development](README.md#development)
for the SDK command. The first build needs network access. The checks and
work package rules are in [AGENTS.md](AGENTS.md).
[ARCHITECTURE.md](ARCHITECTURE.md) has the code map and the traps.

Gradle builds the shared Rust crate for the host JVM tests and for Android
packaging. To run just the Rust checks from the repository root, use

```sh
cd app/src/main/rust
rustup component add clippy rustfmt
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

For the standalone Rust launcher, follow the [build and test guide](rust-launcher/README.md). It shares the Android-free modules above. Check both launchers after changing a shared module, preference format or shared string.

CI runs the instrumented tests on emulators. UI, accessibility, device
permissions and hardware-specific behaviour also need the device checks in
[docs/RELEASE_CHECKLIST.md](docs/RELEASE_CHECKLIST.md).

English is the only language kept complete. The other languages are community
translations: a translation change needs a review by a native speaker, and no
other change waits for one.
