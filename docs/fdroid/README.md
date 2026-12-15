# F-Droid

The [draft recipe](com.parem.launcher.yml) targets v6.3.0 (112), before
the Rust port. A submission using a Rust tag needs an updated offline
recipe. For a reproducible build, F-Droid would build the selected tag
from source, verify it against the GitHub release APK and distribute that
signed APK if accepted.

With the same signing certificate, updates could move between GitHub
and F-Droid. Google Play signs installs with a different key. To switch
between differently signed builds with the same application ID, export
settings, uninstall, install the other build and import settings.

IzzyOnDroid’s [inclusion policy](https://izzyondroid.org/docs/general/AppInclusionPolicy/#ai-policy)
says applications created fully or partly with generative AI will most likely be
rejected and that vibe-coded apps will be rejected (checked 2026-11-13); verify
the current policy before submission. This is separate from F-Droid’s policy.

## What to check in a Rust release

- **Source dependencies.** The app uses Android framework views and
  JobScheduler. Cargo builds the native library and the tool that generates
  Android callback classes. Check `rust-launcher/Cargo.lock`,
  `rust-launcher/tools/Cargo.lock` and the Full feature's cryptography
  dependencies. No Play Services, Firebase, analytics or crash SDKs.
- **Dependency information.** `dependenciesInfo { includeInApk = false }`
  in `rust-launcher/build.gradle` keeps the dependency block out of the
  Full APK. The old recipe builds `app/build.gradle` at its pinned tag.
- **Fastlane metadata** in `fastlane/metadata/android/` (title, summary,
  description, icon, feature graphic, screenshots, per-versionCode
  changelogs). F-Droid reads it from the tag, so a release must add
  `changelogs/<versionCode>.txt`, as the release step already says.
- **Prebuilt files.** The only ones are `gradle/wrapper/gradle-wrapper.jar`
  (F-Droid swaps in its own Gradle) and `web/grant/vendor/` (the GitHub Pages
  grant page, not in the APK; the recipe `scandelete`s it).

## Anti-features

`NonFreeNet`: daily wallpapers are downloaded from third-party hosts picked
from the project's GitHub Pages list, and currency rates come from the ECB.
The tracked wallpaper list at 2026-11-13 names Unsplash and Pexels; the live list
was not checked and can change. Both run only after the user opts in (daily
wallpapers toggle, typing a currency conversion). Weather also uses Open-Meteo.
This is a proposed classification, not a determination by F-Droid; review its
current guidance and all network flows before submission. Web search and the
GitHub link open in the browser.

## Reproducibility check

```
scripts/check-reproducible.sh [ref] [signed.apk]
```

The checker follows the release workflow at the requested commit. Rust
releases use `-PrustLauncher :rust-launcher:assembleFullRelease`. Older
tags build the Kotlin app with that tag's flavour setup. Use Actions →
Reproducible build → Run workflow with the release tag.

Two fresh clones at different paths must produce byte-identical unsigned
APKs. With a signed APK, the checker also compares entries while ignoring
signature files. The Rust release workflow signs the unsigned Gradle output
with `apksigner`.

Build from a checkout where Gradle can read the Git revision. A source
archive or a container missing the worktree’s Git directory can produce
`NO_VALID_GIT_FOUND` in `META-INF/version-control-info.textproto`. That
changes the APK even when the code and resources match. Check that the
signed APK and both clones use the same commit.

F-Droid's signature and ZIP-layout verification is separate. If the local
check passes but F-Droid's fails, compare the JDK, SDK, NDK, Rust toolchain,
crate sources and ZIP layout. CI builds with Temurin 17. The script keeps
the build directories on a mismatch for inspection with `diffoscope`.

## Submitting (Patric)

1. Select the published release tag to submit. Verify the chosen tag and APK
   before filling the draft recipe.
2. Run the "Reproducible build" workflow with that tag. It must pass.
   A Rust release needs a new offline build recipe. Build the Full
   release from the repository root with `-PrustLauncher` and
   `:rust-launcher:assembleFullRelease`. Keep the shared `app/` source and
   resources available. Provide the pinned NDK, SDK, Rust toolchain, four
   Android targets and locked crate sources before the offline build.
   Check the [build requirements](../../rust-launcher/README.md#prerequisites)
   and the generated callback classes. Validate the recipe with F-Droid's
   own tooling before submitting.
3. Check `com.parem.launcher.yml` (here). The author name and the release
   certificate in `AllowedAPKSigningKeys` are filled in; confirm the
   certificate with `apksigner verify --print-certs ParemLauncher-<tag>.apk`.
   If the tag is not the one the recipe names, change `versionName`,
   `versionCode`, `commit`, `CurrentVersion` and `CurrentVersionCode` to match
   it.
4. Fork https://gitlab.com/fdroid/fdroiddata, add the file as
   `metadata/com.parem.launcher.yml`, check it with
   `fdroid readmeta && fdroid lint com.parem.launcher && fdroid build -v -l com.parem.launcher`
   (the fdroidserver docker image works if you don't want it installed),
   and open a merge request with the text below.

### Merge request text

> **New app: Parem Launcher** (`com.parem.launcher`)
>
> A text-only home screen launcher focused on calm phone use: one search bar
> for apps, calculator, unit and currency conversion and quick actions; screen
> time, app limits, focus mode, quiet notifications and optional grayscale.
> Fork of Olauncher (already in F-Droid), GPL-3.0-only.
> Parem is written by AI coding agents under Patrick's direction.
>
> - Source: https://github.com/Pilves/parem-launcher
> - Reproducibility candidate: `Binaries` names the signed release APK and
>   `AllowedAPKSigningKeys` names its certificate. **Replace this sentence with
>   the actual tag, APK and local check results before submitting.** The local
>   check compares two unsigned builds and, when supplied the signed APK,
>   their entries excluding signature files. F-Droid's full signature/layout
>   verification is separate.
> - Anti-features: `NonFreeNet` (opt-in wallpapers from Unsplash and other hosts, ECB currency
>   rates). No trackers, no proprietary dependencies.
> - Permissions worth explaining: the accessibility service is used only for
>   double tap to lock the screen, off by default; `WRITE_SECURE_SETTINGS` (grayscale) is
>   granted once over adb, through in-app wireless-debugging pairing on the
>   device itself, a WebUSB page or a plain adb command; `ACCESS_HIDDEN_PROFILES` is for Private Space support;
>   `PACKAGE_USAGE_STATS` powers screen time and app limits, read on the
>   device only; the notification listener is disabled until the user turns
>   on quiet notifications; device admin is an optional fallback for screen
>   lock when the accessibility service is off; `POST_NOTIFICATIONS` is asked
>   for only when grayscale pairing starts, because the pairing code is typed
>   into a notification.
> - Fastlane metadata, screenshots and changelogs are in the repo.
>
> I am the developer and agree to the app being published in F-Droid.

Use the draft text only after verifying each statement against the submitted
tag, APK and actual check results; amend it if a check did not pass.
