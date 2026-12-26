<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
  <img src="docs/images/hero-light.png" width="100%" alt="Parem. Keep Home short. Four app names on Home beside an agenda and shopping list in Widget space.">
</picture>

<p align="center">
  <a href="https://github.com/Pilves/parem-launcher/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Pilves/parem-launcher?style=flat-square&label=release&color=1E6B59"></a>
  <img alt="Android 10 or newer" src="https://img.shields.io/badge/Android-10%2B-1E6B59?style=flat-square">
  <a href="LICENSE"><img alt="Licence: GPLv3" src="https://img.shields.io/badge/licence-GPLv3-1E6B59?style=flat-square"></a>
  <a href="https://github.com/Pilves/parem-launcher/actions/workflows/debug-build.yml"><img alt="Build status" src="https://img.shields.io/github/actions/workflow/status/Pilves/parem-launcher/debug-build.yml?branch=master&style=flat-square&label=build"></a>
</p>

<p align="center">
  Parem is a minimal Android launcher. Keep a few app names on Home, give widgets a page of their own and swipe up for everything else.
</p>

<p align="center"><strong>No ads. No accounts. No catch.</strong></p>

<p align="center">
  <a href="https://github.com/Pilves/parem-launcher/releases/latest"><strong>Download the APK</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="#google-play"><strong>Join the Google Play test</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://pilves.github.io/parem-launcher/">Website</a>
</p>

## A home screen made of words

![Four text shortcuts on Home, a separate page with two sample widgets, and a light Home with the agenda above the shortcuts.](docs/images/home.png)

Choose up to eight shortcuts. The four here are Phone, Messages, Camera and Calendar.

- **Your widgets.** Hold an empty spot on Home and tap **Widgets**. Keep an agenda on Home or move it to Widget space. You can assign a swipe to open that page.
- **Your gestures.** Swipes and double tap do what you tell them. Optional gesture letters open apps.
- **Your look.** Dark, light or system theme, switched on a schedule or with sunrise and sunset. Icons and icon packs are optional.

## One search field for the little things

![Parem converts five kilometres to miles in dark mode and offers a ten-minute timer in light mode.](docs/images/search.png)

Swipe up and type. Initials and partial names work. A single app match can open by itself; you can turn this off, and it is suppressed for screen readers and value queries. The same field does the rest:

| Type | You get |
|---|---|
| `ps` | Play Store, by initials |
| `s ki` | Shaurmas Kitchen, by word prefixes |
| `2+2` | A live result, with `+ - * / % ^`, `×`, `÷` and parentheses. Tap it or press Enter to copy it |
| `5 km to mi` | A unit conversion |
| `100 eur in usd` | A currency conversion at European Central Bank rates |
| `alarm 7:30`, `timer 10m` | The details passed to your Clock app |
| `event friday 3pm dentist` | The details passed to your Calendar app |
| `0612 3456` or `555-123-4567` | Enter opens the dialer with that number |
| A leading space, then your query | Enter searches Google |
| `!w query` | A DuckDuckGo bang search, also `!yt` and others |

It also finds app shortcuts and Parem's own settings, and your contacts if you opt in.

## Five seconds to change your mind

![Mindful pause asks why you are opening Feed. Focus mode shows two allowed apps and the option to set a schedule.](docs/images/calm.png)

If you open an app out of habit, try adding a pause to just that app. Every Calm tool is optional.

- **Mindful pause:** add a question and a five-second wait before opening a configured app.
- **Quiet notifications:** eligible notifications from apps you haven't allowed move out of the shade into a quiet list. Parem excludes some system apps and categories, including notifications identified as calls, alarms, media, navigation or system alerts; apps can label notifications differently. Eligible items are held for 8 hours, or until a time of day you choose, and then return to the shade. Home shows how many are held. A sound or vibration may still occur. Make silent opens Android notification settings; notifications made silent may remain in the shade.
- **Focus mode:** timed sessions or weekly schedules. Up to 5 allowed apps; the default phone app is allowed when Android identifies it.
- **Screen time:** today's total on home, a 7-day graph and a weekly review.
- **App limits:** a daily allowance per app, then a warning you can override.
- **Grayscale** can run now, during Focus, after a limit or per app. Grant the one-time permission from a computer. The GitHub APK also offers setup on the phone.

Screen time and app limits need usage access. Mindful pause works without it. Quiet notifications need notification access.

Limits, pause and focus cover apps opened through Parem. They are speed bumps, not a lock, and you can always get past them.

<sub>Screens show the Play edition with a sample app and sample widgets. Widgets come from installed apps.</sub>

<details>
<summary><strong>Full feature list</strong></summary>

### Minimal home screen

- Text-only home screen with up to 8 pinned apps
- Swipe gestures: up for app drawer, down for notifications or search, left/right for configurable actions
- Date, time, battery and weather at a glance
- Dark, light or system theme with automatic scheduling (manual times or sunrise/sunset)
- Configurable text size, alignment and daily wallpaper rotation

### Widgets

- Hold the Home background and choose **Widgets**. Tap **Add widget** to put one there, or select **Add to Home instead** before choosing the widget. **Add widget** stays under the last one until you have six. Hold the empty part of the page for **Move from Home…**, **Resize widgets** and **Settings**; holding a widget opens its own options
- Tap the bar under a widget to resize it, choose its height from a list or move it between pages. You can have six widgets in total, Home included
- Choose **Resize widgets** in that menu to drag the bars up or down. In Widget space, hold a bar before dragging to reorder. Tap a widget or press Back when you are done. Until you choose it, a swipe that starts on a bar works like any other swipe
- If a transparent widget blends into the page, tap its bar and choose **Edit widget › Widget background** to put a light or dark background behind it
- With animations off, use the bar’s menu to reorder
- Choose **Open widget space** for either horizontal swipe in Settings. Press Back or swipe across the page background to return to Home
- Swap, remove, reorder or place widgets above or below your app list. **Lock home layout** in Settings also locks the widgets on Home and stops you adding any there
- Search in the widget picker

### Digital wellbeing

- **Focus mode:** timed sessions (25 minutes, 1 hour, 2 hours, or until you disable it) or weekly schedules that block all but up to 5 allowed apps
- **Screen time graph:** 7-day usage bar chart. Tap the home screen time display to view it
- **Screen time limits:** soft per-app time limits with warnings when exceeded
- **Mindful pause:** add a five-second pause before opening a configured app through Parem. A time limit is optional
- **Configurable double tap:** lock screen, open app, notifications, search, camera, flashlight, a 25-minute focus session, grayscale on or off, or nothing

### App drawer

- Per-app daily usage time and open count ("1h 23m · 7×") shown next to apps with recorded activity; usage time requires usage access
- Sort apps by usage time
- Hold an app in the drawer to rename it, set a limit, pause or grayscale under **Calm**, or use **Manage app** for app info, hiding and uninstalling
- App renaming and per-profile (work profile) support

### Gestures and shortcuts

- **Custom swipe actions:** left and right swipes can open an app, notifications, the quiet list, search, lock screen, camera, flashlight, a 25-minute focus session, grayscale on or off, or do nothing
- **Gesture letters:** draw letter shapes (A, C, L, M, N, O, S, V, W, Z) on the home screen to launch assigned apps
- **App folders:** group up to 4 apps into a named folder on any home screen slot

### Personalization

- **Icon packs:** load icons from third-party ADW-compatible icon packs
- **Weather display:** current temperature on the home screen date line via Open-Meteo (free, no API key)
- **Theme schedule:** automatic dark/light switching by time or sunrise/sunset
- **Settings backup and restore:** export/import supported settings as JSON. Android cloud backup leaves Parem out

### Also included

Tablets and foldables, TalkBack, hardware keyboards, Android font sizes up to 200%, work profiles, and Private Space on Android 15 and later.

</details>

## What goes online

Parem has no account, no server of its own, and no analytics, ad or tracking code. Contacts, notifications and app search are handled on your phone, and Parem never requests your device's location permission.

| Feature | When | What happens |
|---|---|---|
| Weather | Off by default | The place name you type and your languages, then the rounded coordinates of the one you pick, go to Open-Meteo |
| Daily wallpaper | Off by default | A list from GitHub, then images from third-party hosts |
| Currency | When you type a conversion | A fixed download of European Central Bank rates, at most daily. Your query isn't in it |

Like any connection, these show the service your IP address and the time, and Android's standard header adds your Android version and phone model. Web searches open in your browser (Google after a leading space, DuckDuckGo for `!bangs`), or in your phone's search app when no app matches. Without a search app, those go to Google in your browser too.

Parem's crash reports are off by default and sent only by you. On the Play build, Android can also report crashes to Google if your phone shares diagnostics.

Android cloud backup leaves Parem out, and Export settings moves your setup. A phone-to-phone transfer you start on Android 12 or later can still carry your settings.

Double tap to lock is optional. After you agree, it uses Android's accessibility service only to lock the screen. The service sees only taps inside Parem and cannot read your screen. An optional device admin fallback also only locks the screen.

The [privacy policy](https://pilves.github.io/parem-launcher/privacy.html) goes through all of it, feature by feature.

## How Parem is made

Parem is written by AI coding agents under Patrick's direction. It builds on [Olauncher](https://github.com/tanujnotes/Olauncher) by [tanujnotes](https://github.com/tanujnotes) and its contributors. The source, tests and CI runs are public, so you can check the work yourself. [Read the story](https://pilves.github.io/parem-launcher/story/).

Since v7.0.0, the GitHub APK and Google Play both ship the [Rust launcher](rust-launcher/README.md). Rust implements Home, search, settings, widgets and services. Android supplies the views and system APIs. There are no Google Play Services, Firebase or analytics SDKs.

| What we check | How |
|---|---|
| Rust launcher | [CI](.github/workflows/rust-launcher.yml) builds both editions and checks the APKs and the Play bundle for four processor architectures. [Unit tests](.github/workflows/unit.yml) cover both editions and the Android adapter generator. [Smoke tests](.github/workflows/smoke.yml) exercise Home, search, resizing and Settings on an Android 14 emulator. |
| Compatibility | Every pull request updates a v6.3.1 install to the Rust launcher on an emulator. The [comparison suite](rust-launcher/tests/parity/README.md) runs the Kotlin v6.3.1 and Rust launchers on the same emulator. |
| Performance | The [measurement guide](rust-launcher/tests/performance.md) covers cold starts, returns to Home, opening the drawer, typing and memory use. |
| Release builds | [Smoke tests](.github/workflows/minified-release-smoke.yml) exercise both editions on an emulator with disposable signing keys. The [release checklist](docs/RELEASE_CHECKLIST.md) covers upgrades, hardware and battery use on real devices. |

## Get Parem

Parem needs Android 10 or newer. It replaces your home screen, so setup asks you to make it your home app. Your apps stay installed and you can switch back any time.

### GitHub

Download the APK from the [latest release](https://github.com/Pilves/parem-launcher/releases/latest) and install it. To update a GitHub install, install the new APK over your existing one, without uninstalling or clearing data. Exporting settings first gives you a backup. If you installed from Google Play, update through Play to keep your data.

### Google Play

Parem is in closed testing on Google Play. **Join the group first, then open the test link. The order matters.**

1. **Join the group.** Open the [tester group](https://groups.google.com/g/parem-testers) and join with the Google account you use for Play on your phone.
2. **Then open the test.** On your Android phone, open the [Play test link](https://play.google.com/apps/testing/com.parem.launcher) with that same account and tap Become a tester.
3. **Install Parem** from Google Play.

Then keep it as your home app for a while. A few things to try: add a widget to Widget space, type `5 km to mi` or `timer 10m` in the search field, and hold the Home background for a 25-minute Focus. Please stay in the test for at least 14 days.

To report a problem or an idea, use **Settings › About Parem Launcher › Send feedback**. It opens Parem on Google Play, where you can leave private feedback for the developer.

Already using the GitHub APK? Export your settings and uninstall it before step 3. If you turned on device admin locking, turn it off first in Parem's Settings › Gestures (Settings › Backup and about › Android in 7.0.x), or Android won't let you uninstall. The two builds are signed differently, so moving between them means uninstalling, which erases Parem's data.

The GitHub APK can also grant grayscale by pairing over wireless debugging on the phone. The Play build grants it from a computer only.

### Feedback

Send bugs and ideas to [info@chaidla.ee](mailto:info@chaidla.ee) or open an [issue](https://github.com/Pilves/parem-launcher/issues). To include a crash report, turn on Settings > About Parem Launcher > Crash reports (Settings > Backup and about > Crash reports in 7.0.x). Parem saves a report when its own code hits an internal error and offers it the next time it starts. You choose whether to send it. It does not record other crashes, so tell us what you were doing when one happened.

## Development

Use Linux x86-64, JDK 17, [rustup](https://rustup.rs/) and the Android SDK command-line tools. Set `ANDROID_HOME` to the SDK and put `cargo` on your path. From the repository root, build a Rust debug APK with

```sh
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" "platforms;android-36" "build-tools;36.0.0" "ndk;29.0.14206865" "platform-tools"
./gradlew :rust-launcher:assembleFullDebug
```

Find it at `rust-launcher/build/outputs/apk/full/debug/rust-launcher-full-debug.apk`. This installs alongside the published app. It can replace an older Parem debug install signed with the same key. The first build downloads the pinned Rust compiler, Android targets and locked crates.

See [Build the Rust launcher](rust-launcher/README.md) for the Play build, a permission-free preview and upgrade checks. The Kotlin app that shipped up to v6.3.1 is on the `release/6.3` branch.

- [ARCHITECTURE.md](ARCHITECTURE.md): code map, conventions, how to trace a feature through the code, and the release process
- [CONTRIBUTING.md](CONTRIBUTING.md): what you need to build; the rules and checks are in [AGENTS.md](AGENTS.md)
- [CHANGELOG.md](CHANGELOG.md): what changed in each release

## Credits and licence

Parem began as a fork of [Olauncher](https://github.com/tanujnotes/Olauncher) by [tanujnotes](https://github.com/tanujnotes). The original launcher and its contributors remain part of its story.

Free and open source under the [GNU GPLv3](https://www.gnu.org/licenses/gpl-3.0.en.html). See [LICENSE](LICENSE).

<p align="center">
  <br>
  Parem is Estonian for "better". As in: better things to do than stare at a phone.
</p>
