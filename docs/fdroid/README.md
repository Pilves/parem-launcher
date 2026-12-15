# F-Droid

Parem can be submitted to F-Droid's main repo as a **reproducible build**:
F-Droid would build the tag from source, check that it matches the GitHub
release APK, and publish that signed APK if the submission is accepted. No
submission is claimed here. If F-Droid accepts that same signing certificate,
updates can move between GitHub and F-Droid. The Play build may have a
different signing certificate; because the application ID is the same, moving
between channels with different keys requires exporting settings, uninstalling,
installing the other build and importing settings. IzzyOnDroid’s [inclusion policy](https://izzyondroid.org/docs/general/AppInclusionPolicy/#ai-policy)
says applications created fully or partly with generative AI will most likely be
rejected and that vibe-coded apps will be rejected (checked 2026-11-13); verify
the current policy before submission. This is separate from F-Droid’s policy.

## What the repo already satisfies

- **No proprietary dependencies.** The Android dependencies include AndroidX,
  Material Components and WorkManager. The Rust library is compiled from
  source with crates pinned by `app/src/main/rust/Cargo.lock`. No Play
  Services, Firebase, analytics or crash SDKs.
- **No dependency-info blob.** `dependenciesInfo { includeInApk = false }` in
  `app/build.gradle` keeps Google's encrypted dependency block out of the APK
  signing block (F-Droid's scanner rejects it). The Play bundle keeps it.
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

Builds the unsigned release APK of `ref` twice from fresh clones at different
paths and fails if the two differ. Given a signed APK (the GitHub release
asset), it also compares its entries against the build with signature files
ignored. Run it on CI only: Actions, then "Reproducible build", then Run
workflow (optionally with a release tag). It needs two full release builds.

The entry comparison is a quick check, not F-Droid's own. F-Droid copies our
signature onto its build with `apksigcopier` and runs `apksigner verify`,
which also needs the ZIP layout to match. The release workflow builds with
`assembleFullRelease` and lets AGP sign, so the layout is the plain AGP output on
both sides. If a tag ever fails F-Droid's check while this script passes, the
JDK is one possible cause: CI builds with Temurin 17. The draft recipe does not
currently pin a JDK; verify the F-Droid build environment and, if needed, add
a compatible JDK 17 setup to the recipe. If builds still differ, compare them
with `diffoscope` on the kept build directories.

## Submitting (Patric)

1. Select the published release tag to submit. Verify the chosen tag and APK
   before filling the draft recipe.
2. Run the "Reproducible build" workflow with that tag. It must pass.
   The draft recipe targets a release before the Rust port. For a tag that
   contains `app/src/main/rust`, first adapt the recipe to provide the pinned
   NDK, rustup toolchain, four targets and locked crates before the offline
   Gradle build. See [the build requirements](../../CONTRIBUTING.md).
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
