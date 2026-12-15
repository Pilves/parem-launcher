# Build the Rust launcher

The next Parem release builds both editions from `:rust-launcher`.
All handwritten launcher code in these packages is Rust, including Home,
settings, widgets, services and Full edition setup. Android supplies the
views and system components. The Rust build tool generates the small callback
classes that D8 turns into DEX. Rust implements their behaviour. Full also
uses third-party cryptography libraries with native code.

The Kotlin comparison app in `:app` and the Java accessibility probe in
`tests/parity` stay outside these packages. The two launchers share Android-free
Rust algorithms, strings, launcher icons and backup rules.

## Choose a build

| Purpose | Tool | Application ID |
| --- | --- | --- |
| Full APK for GitHub or Play bundle for Google Play | Gradle release | `com.parem.launcher` |
| Upgrade an existing debug install | Gradle debug | `com.parem.launcher.debug` |
| Try a launcher alongside both of those | Cargo Play or Full | `com.parem.launcher.rust` |
| Preview only, with no permissions or Home role | Cargo isolated | `com.parem.launcher.rust.isolated` |

Within each build type, Play and Full use the same application ID.
GitHub and Google Play sign installed releases with different keys. Stay
on the same distribution channel to preserve your data during an update.

## Prerequisites

Use Linux x86-64, JDK 17, [rustup](https://rustup.rs/) and the Android SDK
command-line tools. Set `ANDROID_HOME` to the SDK and `JAVA_HOME` to the JDK.
Gradle must find `cargo` on its path. Tests use Node 22, OpenSSL, `zip`,
`unzip` and `readelf`. The first build downloads the pinned toolchain,
Android targets and locked crates. Run from the repository root.

```sh
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" 'platforms;android-36' 'build-tools;36.0.0' 'ndk;29.0.14206865' 'platform-tools'
```

## Build with Gradle

Gradle takes the app version, application ID, minimum and target SDK
from `app/build.gradle`. The flag includes the Rust module in the build. Use
qualified task names to select it.

```sh
./gradlew -PrustLauncher :rust-launcher:assemblePlayDebug :rust-launcher:assembleFullDebug
./gradlew -PrustLauncher :rust-launcher:assembleFullRelease :rust-launcher:bundlePlayRelease
```

All paths below start at `rust-launcher/build/outputs/`.

| Output | File |
| --- | --- |
| Play debug | `apk/play/debug/rust-launcher-play-debug.apk` |
| Full debug | `apk/full/debug/rust-launcher-full-debug.apk` |
| Full release | `apk/full/release/rust-launcher-full-release-unsigned.apk` |
| Play release | `bundle/playRelease/rust-launcher-play-release.aab` |

Gradle leaves the release outputs unsigned. The
[release workflow](../.github/workflows/release.yml) signs the Full APK
and Play bundle separately. Patric handles the device pass and release tag.

Both editions support computer setup for grayscale. The setup website
recognizes the two Gradle application IDs. Full also supports on-device
setup on Android 11 and later. Play excludes its receiver, notification
permission and pairing dependencies.

## Test an upgrade

Use a disposable emulator with sample data. **A Gradle debug install can
replace an existing Parem debug install signed by the same key.** The main
activity, lock and notification services, widget host ID and preference
formats match the earlier launcher.
No intermediate release of the Kotlin comparison app is needed.

1. Install the earlier debug APK. Set it as Home, complete setup, pin
   apps, add a folder, bind a widget, choose a different theme and enable
   a schedule.
2. Build the matching Rust debug edition with the same debug key and use
   `adb -s emulator-5554 install -r rust-launcher/build/outputs/apk/full/debug/rust-launcher-full-debug.apk`
   for Full. Replace the serial with the one from `adb devices`.
   Leave the existing data intact.
3. Return to Home. Check the default role, setup state, slots, folder
   contents, widget interaction and theme. Check a previously enabled
   schedule on the first resume and again after reboot.

The Play debug regression in
[`scripts/upgrade/run-rust.sh`](../scripts/upgrade/run-rust.sh) seeds a theme
schedule in the v6.3.1 debug app, checks that WorkManager registered the
job under its own Android 14 namespace, then verifies that Rust retired that
job and kept the schedule, Home slot and app UID. Both APKs must use the
same debug key. On a disposable single-user Android 14 emulator run this
from the repository root.

```sh
bash scripts/upgrade/run-rust.sh --disposable-emulator emulator-5554 \
  /path/to/v6.3.1/app-play-debug.apk \
  rust-launcher/build/outputs/apk/play/debug/rust-launcher-play-debug.apk
```

This exercises the upgrade path under a test key. The
[owner checklist](../docs/RELEASE_CHECKLIST.md) covers signed updates.

## Try it alongside Parem

From the repository root, run `cd rust-launcher` and choose a Cargo command.

```sh
cargo run --locked --manifest-path tools/Cargo.toml
cargo run --locked --manifest-path tools/Cargo.toml -- --full
cargo run --locked --manifest-path tools/Cargo.toml -- --isolated --release
```

| Cargo arguments after `--` | APK in `rust-launcher/target/apk/` |
| --- | --- |
| Default | `parem-rust-debug.apk` |
| `--full` | `parem-rust-full-debug.apk` |
| `--isolated --release` | `parem-rust-isolated-release.apk` |

The isolated variant has no requested permissions, Home role, services or
manifest receivers. Use it for a first look on a phone or tablet. Regular
Play and Full test builds can be selected as Home. For grayscale setup
on a computer these packages offer the command option. To try your current
settings here, export and import a copy. Android widget bindings and system
permissions belong to each install.

A normal build supports Android 10 and later on arm64-v8a, armeabi-v7a,
x86 and x86_64. Add `-- --abi arm64-v8a` to the default command for a
smaller, faster build on one architecture. A later build of the same
variant overwrites the APK.

Cargo always optimizes native code for speed. `--release` turns Android
debugging off. Every standalone APK uses a **local test key** under
`target/apk/`. Keep that directory if you intend to update a test install.
A new key cannot update it. Keep keys out of version control.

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
For a single-architecture test APK, pass the matching `--abi` option to the
checker. For distribution builds `--release` requires all four architectures,
the release application ID, a non-debuggable app and the version from
`app/build.gradle`. Check the signing identities separately.

```sh
node tests/check-package.mjs play target/apk/parem-rust-debug.apk
node tests/check-package.mjs full target/apk/parem-rust-full-debug.apk
node tests/check-package.mjs isolated target/apk/parem-rust-isolated-release.apk
node tests/check-package.mjs play --gradle build/outputs/apk/play/debug/*.apk
node tests/check-package.mjs full --gradle build/outputs/apk/full/debug/*.apk
node tests/check-package.mjs play --release build/outputs/bundle/playRelease/*.aab
node tests/check-package.mjs full --release build/outputs/apk/full/release/*.apk
```

Build the default Cargo Play debug APK above for the
[smoke test](tests/android-smoke.mjs). Use an unlocked English test emulator
with one user and no existing `com.parem.launcher.rust` install or retained data.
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
