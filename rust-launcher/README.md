# Build the Rust launcher

This is an opt-in implementation of Parem. All handwritten launcher code in
these builds is Rust, including the Home screen, settings, widgets, services
and Full edition setup. The original `:app` module still produces the normal
releases. Both implementations use the same Android-free Rust algorithms,
strings, fonts and other resources.

Android runs the views and platform components. The Rust build tool writes
small callback classes for Android, which D8 turns into DEX. Rust owns their
behaviour. Neither the Kotlin app nor the Java accessibility probe in
`tests/parity` is part of these APKs. The Full build also uses third-party
cryptographic libraries with native code.

## Try it alongside Parem

Use a Linux x86-64 host with JDK 17, [rustup](https://rustup.rs/), Android SDK
command-line tools and `ANDROID_HOME` set to the SDK. Use Node 22 for the test
scripts. The first build downloads the pinned toolchain and locked crates.
Run from the repository root.

```sh
sdkmanager 'platforms;android-36' 'build-tools;36.0.0' 'ndk;29.0.14206865' 'platform-tools'
cd rust-launcher
cargo run --locked --manifest-path tools/Cargo.toml
```

The APK appears in `rust-launcher/target/apk/`. A normal build covers Android
10 and later on arm64-v8a, armeabi-v7a, x86 and x86_64. Add `-- --abi arm64-v8a`
for a smaller, faster local build on a single architecture. A later build
of the same variant overwrites the APK.

| Cargo arguments after `--` | APK in `target/apk/` | Application ID |
| --- | --- | --- |
| Default | `parem-rust-debug.apk` | `com.parem.launcher.rust` |
| `--full` | `parem-rust-full-debug.apk` | `com.parem.launcher.rust` |
| `--isolated --release` | `parem-rust-isolated-release.apk` | `com.parem.launcher.rust.isolated` |

The isolated variant has no requested permissions, Home role, services or
receivers. Use it for a first look on a phone or tablet. Regular Play and
Full test builds share one install and can be selected as Home. Existing
Parem settings stay in Parem. Export and import a copy to try them here.
Android widget bindings and system permissions belong to each install.

```sh
cargo run --locked --manifest-path tools/Cargo.toml -- --full
cargo run --locked --manifest-path tools/Cargo.toml -- --isolated --release
```

Cargo always optimizes native code for speed. `--release` turns Android
debugging off. Every standalone APK uses a **local test key** under
`target/apk/`. Keep that directory if you intend to update an existing
test install. A new key cannot update it. Keep keys out of version control.

## Test an upgrade

Gradle uses the original version, application ID, activity and service
names and widget host ID. **A debug install can replace an existing Parem
debug install signed by the same key.** Use a disposable emulator with
sample data. Do not select a release key for these checks.

```sh
# From the repository root
./gradlew -PrustLauncher :rust-launcher:assemblePlayDebug :rust-launcher:assembleFullDebug
./gradlew -PrustLauncher :rust-launcher:assembleFullRelease :rust-launcher:bundlePlayRelease
```

Find the APKs under `rust-launcher/build/outputs/apk/` and the Play bundle
under `rust-launcher/build/outputs/bundle/playRelease/`. Debug uses
`com.parem.launcher.debug`. Release uses `com.parem.launcher` and stays
unsigned. The flag only adds the optional module. Use the qualified task
names above to select it.

Both editions support the computer setup for grayscale in the compatible
packages. The setup website recognizes the two original application IDs.
The side-by-side APK uses its own ID and offers the command option instead.
Full also supports the on-device setup flow on Android 11 and later. The
Play package excludes its receiver, notification permission and pairing
dependencies.

## Runtime behavior

Home has one page. If the shortcuts and widgets do not fit, Home shows the
original notice with the hidden names. The default launcher prompt takes
priority over first-run tips. When Android recreates the activity, the drawer
restores its search and Settings restores the scroll position.

A visible Home listens for clock, date, battery and format changes. Entering
Home, returning from another app and crossing midnight refresh screen time.
Minute ticks alone do not request the usage history again. In split screen,
the total may lag until the next refresh. Hiding the date line also skips
weather downloads.

On Android 15 and later, changing the private profile invalidates the app
list. Leaving the launcher removes private rows, closes menus containing
private labels and cancels pending automatic launches. Private icons stay
out of the reusable icon cache.

Closing the drawer stops pending shortcut reads between Android calls.
Settings refreshes the rows whose visible or spoken values changed.
Turning off icons releases cached drawables, including Android’s stock icons.

## Verify the build

Run these from `rust-launcher/`. The tools tests also require the Android SDK.
Full host tests use the OpenSSL command-line tool to exercise a local
in-memory TLS exchange.

```sh
rustup component add clippy rustfmt
cargo fmt --check
cargo fmt --manifest-path tools/Cargo.toml --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --features full -- -D warnings
cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets -- -D warnings
cargo test --locked
cargo test --locked --features full
cargo test --locked --manifest-path tools/Cargo.toml
node --test tests/*.test.mjs tests/parity/*.test.mjs
node tests/jni-names.mjs
```

After building all four architectures, verify the artifacts you intend to use.

```sh
node tests/check-package.mjs play target/apk/parem-rust-debug.apk
node tests/check-package.mjs full target/apk/parem-rust-full-debug.apk
node tests/check-package.mjs isolated target/apk/parem-rust-isolated-release.apk
node tests/check-package.mjs play --gradle build/outputs/apk/play/debug/*.apk build/outputs/bundle/playRelease/*.aab
node tests/check-package.mjs full --gradle build/outputs/apk/full/debug/*.apk build/outputs/apk/full/release/*.apk
```

On an unlocked English test emulator with one user and no Rust launcher
install or retained data, run the [smoke test](tests/android-smoke.mjs).
Replace the serial with the one from `adb devices`.

```sh
node tests/android-smoke.mjs --serial emulator-5554 --resize
```

It verifies the test package identity before removal and restores the
display override. See the [parity runs](tests/parity/README.md) for a
comparison with the Kotlin app, including settings transfer, process death
and different screen sizes. See the [measurement guide](tests/performance.md)
for release build comparisons. Keep the [owner device checks](../docs/RELEASE_CHECKLIST.md)
separate, particularly lock, notifications, private profiles, live services,
real-device battery use and the Full setup flow.
