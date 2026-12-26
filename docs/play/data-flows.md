# Parem Launcher: data flows

Evidence behind `web/privacy.html`, and the table the Play Data safety form is checked against.

- Original audit on 2026-11-05 for 6.0.0, rechecked on 2026-12-09 for `v6.3.0`. Those checks included live requests from a desk machine.
- On 2026-12-15 we compared the `v6.3.1` source (versionCode 113) with the Rust launcher. The tables include the unreleased changes after `v7.0.1` (versionCode 116) through M7-WP26. Those changes restrict wallpaper image URLs, add a disclosure and keep network switches local to each device. The public policy still describes the released build. The [earlier audit](https://github.com/Pilves/parem-launcher/blob/v6.3.1/docs/play/data-flows.md) points to the Kotlin implementation.
- The Rust passes checked code, resources and the tracked wallpaper list, not live traffic or the providers' current terms. *Platform default* means expected Android behaviour.
- **Re-check before each release.** Section 7 has the commands.

Rust paths start at `rust-launcher/src/`. `Manifest` means the template at `rust-launcher/AndroidManifest.xml`. `rust-launcher/tools/src/main.rs` generates the flavour manifests, copies the shared resources from `rust-launcher/shared-res/` (`res/` below) and uses the original accessibility package filter for Gradle builds.

## 1. Flows that leave the phone

### 1a. Requests the app makes itself

Every row also exposes **connection metadata** to the host: IP address, time, TLS details, and a User-Agent naming the Android version, phone model and build ID (*platform default*, form `Dalvik/2.1.0 (Linux; U; Android <ver>; <model> Build/<id>)`). No code sets a request header (section 4). Nothing in this table goes to the publisher.

| ID | Host and request | Trigger | Default | What leaves, beyond metadata | Frequency | Evidence | Receiver and retention |
|---|---|---|---|---|---|---|---|
| N1 | `geocoding-api.open-meteo.com/v1/search` | Typing in the Weather sheet | Off until the user opens the sheet | Nonempty trimmed search text once the original input reaches two UTF-16 units, and the code of one of the user's languages or English, such as `en` | After a 300 ms pause in typing. If the first language finds no place of 50,000 people or more by that name, Parem asks again in up to two more: the user's other languages and English. In Japanese, Chinese and Korean a two-character name is first sent with its city suffix added, such as 市, then as typed if that finds none. Typing on stops the older search | `network/weather.rs` (`search_changed`, `search`, `search_url`, `languages`, `full_name`) | OpenMeteo GmbH, Switzerland, independent controller. Logs may hold coordinates, deleted after 90 days ([terms](https://open-meteo.com/en/terms)) |
| N2 | `api.open-meteo.com/v1/forecast` | Home resume with weather enabled and the date line visible | Off | Selected place with latitude clamped to −84°…84°, then both coordinates rounded to 0.05° | About hourly, or 10 min after a failed request | `network/weather.rs` (`forecast_url`, `refresh_weather`), `home/clock.rs` | As N1 |
| N3 | `www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml` | Drawer query shaped like `<amount> <code> [to/in] <code>`, both codes known, and saved rates older than 24 h | No switch. Runs only for a matching query | Fixed URL. The query stays on the phone | 24 h between successes and 10 min between retries, or 30 s while no rates are saved | `omnibox.rs`, `omnibox/rates.rs` | ECB, under Regulation (EU) 2018/1725. Logs max 10 months, personal data max 14 months. Myra Security GmbH sees IPs ([statement](https://www.ecb.europa.eu/services/data-protection/privacy-statements/html/ecb.privacy_statement_website.en.html)) |
| N4 | `pilves.github.io/parem-launcher/wallpapers.json` | Daily new wallpaper enabled and Parem is the default Home | Off | Fixed list URL | Every 8 h with network and sufficient battery, and again when the theme changes, plus up to three retries on failure | `network/jobs.rs`, `network/wallpaper.rs` | GitHub, Inc. / GitHub B.V., as the Pages host. The publisher deploys `web/wallpapers.json` from `master` |
| N5 | `images.unsplash.com` | As N4 when today's image URL differs from the last applied one. A blank entry uses a fixed fallback, and so does a missing list while no daily image is up yet. Otherwise the current image stays | Off | The image choice reflects the theme and either days since the recorded first open (first 10 days) or the date. Hosts could infer how recently Parem was first used | As N4. The URL is stored after successful application | `network/wallpaper.rs` (`list_key`, `pick`, `todays_url`) | Unsplash Inc. |
| N6 | The two allowed image hosts in `web/wallpapers.json`. On 2026-12-16 the tracked list had 749 HTTPS URLs, 741 on `images.unsplash.com` and 8 on `images.pexels.com`. Another 17 dark entries use the fallback | As N5 | Off | As N5 | As N5 | `network/wallpaper.rs` (`pick`), `network/http.rs` (`image_host`) | The publisher can update the list between releases, but an entry on any other host gets the fixed fallback. Check live URLs and redirects separately |

**Provider-policy scope (checked 2026-11-13):** Open-Meteo's linked terms describe 90-day webserver logs for its free non-commercial API and specify usage limits and conditions; check applicability to the intended distribution. The ECB figures in N3 come from its website privacy statement, not a verified trace of the exchange-rate endpoint. The proposed Data safety answers below need a fresh review against current Play guidance and the actual flows before submission.

The user selects a named place in Weather. Parem can also restore that place through settings import or device transfer. A transfer leaves weather and daily wallpaper off. An import preserves the receiving phone’s switches. The app has no location permission and does not ask Android for a position. `network/weather.rs` saves the place and coordinates at geocoder precision. `network/theme.rs` uses them locally for sunrise and sunset. For the forecast, Tallinn’s 59.43696, 24.75353 becomes 59.45, 24.75. A grid cell covers about 16 km² at 59°N and 3.2 km² at 84°. Places beyond 84° get a forecast for the clamped latitude. The 2026-11-05 live API check found differences of up to 1.1 °C across six places from Sydney to Alert, Nunavut. The geocoder includes small villages and airports.

### 1b. Hand-offs to other apps

The user initiates each hand-off. Another app may transmit the data after receiving it. Parem itself does not connect to these sites to open a link.

| ID | What | Trigger | Goes to | Evidence |
|---|---|---|---|---|
| H1 | Typed query | Leading space, then Enter | Default browser, `www.google.com/search?q=` | `omnibox.rs`, `apps/intents.rs` |
| H2 | Typed query | `!bang`, then Enter | Default browser, `duckduckgo.com/?q=` | `omnibox.rs`, `apps/intents.rs` |
| H3 | Typed query | Enter with no matching app | Whichever app handles `ACTION_WEB_SEARCH`. If none does, as H1 | `drawer/results.rs`, `apps/intents.rs` |
| H4 | Website shortcut URL | Tap on a home slot or folder item | Browser | `home/slots.rs`, `home/edit.rs`, `apps/intents.rs` |
| H5 | About and GitHub project, privacy policy, wallpaper source URL | Tap on the settings row | Browser | `settings/table.rs`, `settings/actions.rs`, `apps/intents.rs` |
| H6 | Phone number, from the query or a contact match | Enter or a tap on the line. While an app is listed, a contact match needs the tap | Dialer (`ACTION_DIAL`, no call placed) | `omnibox.rs`, `drawer/providers.rs` |
| H7 | Alarm, timer or event details | Enter on a quick action | Clock or Calendar app | `omnibox/quick.rs` |
| H8 | Crash report text | Send on the crash sheet | User-selected app and recipient | `crash.rs` |
| H9 | Crash report text | Copy on the crash sheet | Clipboard | `crash.rs` |
| H10 | Grant page link, `adb` command | Share or Copy on the grayscale sheet | App the user picks, or clipboard | `calm/grayscale.rs` |
| H11 | Settings export file | User moves or syncs it | Wherever the user puts it | Section 3 |
| H12 | Calculation or conversion result | Copy from the drawer | Clipboard | `omnibox.rs` |

### 1c. Off-device flows the app does not perform

| ID | Flow | Controls | What leaves | Evidence |
|---|---|---|---|---|
| S1 | **Android Auto Backup** to the user's Google Drive | Device backup setting | All three prefs files are excluded from cloud backup. The `<include>` keeps every other domain out. A backup made by an earlier version stays until Android replaces it | `res/xml/backup_rules.xml`, `res/xml/data_extraction_rules.xml` |
| S2 | **Device-to-device transfer** | User, when moving phones, Android 12+ | Main prefs file (section 3), including `CACHED_USAGE_STATS`, `OPEN_COUNTS`, weather coordinates, app choices, website URLs, folders. Android 10 and 11 read the legacy rules and transfer nothing | `res/xml/data_extraction_rules.xml`, `prefs.rs` (`restored`) |
| S3 | **Android vitals** to Google, for crashes and ANRs | Device-level usage and diagnostics sharing for Play installs | System diagnostics, independent of Parem's optional private report | `crash.rs` covers Parem’s Rust panic hook only. See policy section 5 for Android diagnostics |
| S4 | **GitHub Pages** logs for `pilves.github.io/parem-launcher/` | Visitor opens the page | IP and browser details to GitHub. The grant page's CSP blocks page-initiated connections | `settings/table.rs`, `web/grant/index.html`, `.github/workflows/pages.yml` |
| S5 | **Support mail** to the publisher | User writes | Whatever the user includes | Policy sections 4 and 7 |
| S6 | **Send feedback** in Settings opens Parem's Play Store page (Play) or a new, public GitHub issue (GitHub build) | User taps, then writes | Whatever the user includes there. Parem adds nothing | `settings/table.rs` (`URL_FEEDBACK`) |

Device transfer (S2) and settings import restore the saved switches for crash reports and search history. `prefs.rs` clears device-specific state after a transfer. `documents/settings.rs` preserves local exclusions on import. The history switch can return even though the entries themselves stay on the original phone.

- **Weather** and **daily wallpaper** switches are device-only keys in `prefs.rs` (`WEATHER_ENABLED`, `DAILY_WALLPAPER`, with the applied `DAILY_WALLPAPER_URL`). A transfer drops them, an export leaves them out, and an import keeps this phone's current switches, so neither starts requests without a choice on that phone. A saved place still transfers and imports. With weather off, `network/weather.rs` clears the reading and saved place on Home resume. A sunrise theme keeps the place for local calculation.
- **Daily wallpaper** jobs do not transfer. `prefs.rs` marks them stale, then `network.rs` and `network/jobs.rs` reconcile the saved choices with Android’s JobScheduler on resume. Losing the Home role turns the wallpaper switch off.
- **Contact search** also needs the Android permission (`drawer/providers.rs`).
- **Quiet notifications** requires an enabled listener and notification access. The allowed-app list is a setting. It does not activate the listener. Turning the filter off disables the listener at once. It can stay connected for about 2 s to cancel items the user had opened or dismissed, and hides nothing in that time (`services/quiet.rs`).

### 1d. Local network

| ID | Flow | Trigger | What | Evidence |
|---|---|---|---|---|
| L1 | mDNS discovery of `_adb-tls-pairing._tcp` and `_adb-tls-connect._tcp` | User enters the grayscale pairing code in Full | Service-type queries on the LAN. Only a result matching the phone's own address is used, and the connection is to `127.0.0.1` | `pairing.rs`, `pairing/discovery.rs`, `pairing/transport.rs` |

## 2. Data handled on the phone

| Data | Source and gate | Held where | Sent by the app? | Evidence |
|---|---|---|---|---|
| App labels and package names, including the work profile and unlocked Private Space | `LauncherApps`, `<queries>` and `ACCESS_HIDDEN_PROFILES` | Memory. User choices in main prefs | No | `apps/list.rs`, `Manifest` |
| App shortcut package, ID and label (may include a contact or chat name) | `LauncherApps.getShortcuts` while Parem is default Home | Memory. Optional launch history stores only `package\|user` | No | `drawer/providers.rs`, `drawer/history.rs` |
| Names and first usable number for up to 2,000 contacts | Requires both the Contact search switch and `READ_CONTACTS` | Drawer memory only | No. Number can go to dialer (H6). Calls and contact matches stay out of history | `drawer/providers.rs`, `drawer/results.rs` |
| Per-app foreground time | `PACKAGE_USAGE_STATS`, granted in Android settings | Today's map in main prefs, otherwise memory | No, but see S2 | `calm/usage.rs`, `calm/usage/reader.rs` |
| Foreground app, for per-app grayscale | Usage access while per-app grayscale monitors the foreground with the display on and Parem in the background | Session state. The marked-app list and a device-specific active flag live in main prefs | No | `calm/grayscale.rs`, `calm/grayscale/watch.rs` |
| Open counts per package, today | Counts launches without usage access. Skips Private Space and counts quiet-list opens only for the personal profile | Main prefs | No, but see S2 | `apps/intents.rs`, `calm/limits.rs`, `services/listener.rs` |
| Notification package, category, flags, media status and title | Listener disabled by default. Requires notification access | Title read only to display it. Body is never read by Parem code. Android holds the snoozed notification | No | `Manifest`, `services/listener.rs`, `services/quiet.rs` |
| Android notification keys, which may include an app-chosen tag, with the time each is due back (stored as that time minus 8 h) and the `Notification.when` of items the user opened or dismissed | Same | `quiet_keys`. Releasing a snooze removes its key. Android 10 cannot release one early, so the key stays until the hold ends. Opening or dismissing an item marks it for cancellation on a matching repost, and its key stays until then. When its app is allowed or the filter is turned off, that mark works for 10 s. An item that comes back when its hold ends stays in the shade and its key is removed. Until the listener disconnects, memory keeps that key and the item's `Notification.when`, and those of everything in the shade when the listener connected, so the same version is not hidden again. On listener connection and list reads, Parem prunes absent keys more than 10 min past their due time. Failed releases can leave keys behind | No. Excluded from backup and export | `services/keys.rs`, `services/listener.rs` |
| Allowed notification apps and the daily return time | User picks | Main prefs | No. Included in transfer and export | `services/quiet.rs`, `services/listener.rs` |
| Omnibox text | Typed | In memory. Android can also keep the current query (up to 4,096 UTF-8 bytes) in activity state to restore an open drawer, even with history off | See H1–H3, H6, H7 and H12 | `drawer.rs`, `saved.rs`, `omnibox.rs` |
| Search history, max 5 | Opt-in, default off | `omnibox_history` file | No. Excluded from backup and export. Cleared when turned off | `drawer/history.rs`, `prefs.rs` |
| Rust panic report with version, time, source file and line if known, and a backtrace. Capped at 64 KiB | Opt-in, default off | `noBackupFilesDir/crash.txt` | Only by H8 or H9. Dismissing the sheet or switching reports off deletes the file | `crash.rs` |
| Weather place, coordinates, last temperature | User selection, import or transfer | Main prefs. Turning weather off removes the temperature. Only a sunrise theme keeps the place | N1, N2 | `network/weather.rs` |
| Sunrise and sunset times | Computed from the saved coordinates | Memory | No | `network/theme.rs` |
| Accessibility events | Click events from Parem’s release and debug packages only. No window content | Nothing | No | `rust-launcher/res/xml/accessibility_service_config.xml`, `services/lock.rs` |
| Device admin | `force-lock` policy only | Nothing | No | `rust-launcher/res/xml/policies.xml` |
| Pairing code | User enters it in a notification reply in Full only | In memory with a temporary RSA key | Loopback only | `pairing.rs`, `pairing/identity.rs`, `pairing/transport.rs` |
| Display colour setting | `WRITE_SECURE_SETTINGS`, granted through adb | Android settings. Device-specific prefs preserve the previous setting | No | `calm/grayscale.rs`, `prefs.rs` |
| Battery level, torch state | Home display and torch gestures | Memory | No | `home/clock.rs`, `home/updates.rs`, `home/torch.rs` |
| Android log entries with method and error type | Android call failures or Rust panics caught at the Android boundary | Android's device log | No | `bridge.rs` (`report`) |

An update can still display a pending `v6.3.1` report. That format includes the exception message and stack trace, Android API level, manufacturer, model, thread, app version and time. The Rust panic hook omits the panic message and device details. The Android bridge logs the method and error type without exception text.

## 3. Storage matrix

Cloud backup excludes all three prefs files. Device transfer, on Android 12+, carries the main file only. Android 10 and 11 read `backup_rules.xml`, which excludes all three for both. Every section keeps its shared-preferences `<include>`, because an `<include>` turns off the default of backing up everything.

| Store | Holds | Backup and transfer | Settings export |
|---|---|---|---|
| `com.parem.launcher.xml` (main prefs) | All settings, usage cache, open counts, weather, rates cache | Excluded from cloud. Included in Android 12+ device transfer | Yes, minus widgets, usage cache, open counts, cached weather and rates, onboarding and other local keys (`documents/settings.rs`, `prefs.rs`) |
| `com.parem.launcher.omnibox_history.xml` | Search history | Excluded | No |
| `com.parem.launcher.quiet_keys.xml` | Notification keys | Excluded | No |
| `noBackupFilesDir/crash.txt` | Crash report | Excluded by Android | No |
| `files/custom_font` | Copy of the font the user chose, up to 32 MiB | Excluded | Only the font choice, never the file (`documents/font.rs`) |
| `Downloads/parem_settings.json` | Export, plain JSON, includes weather coordinates and city | Not app data. Survives uninstall and Clear storage | Created by Export (`documents.rs`) |

`prefs.rs` (`restored`) clears device-specific state after a transfer. For settings import, `documents.rs` reads the selected document and `documents/settings.rs` validates its contents before replacing settings.

## 4. Source and package checks

Checked `rust-launcher/src/`, the manifest template, Gradle packaging and Cargo dependencies.

- No location permissions or location providers. See N1 and N2 for the saved place.
- No `WebView` or `android.webkit`.
- No Firebase, Crashlytics, Sentry, ACRA, analytics, ads or Play Services SDK. `rust-launcher/Cargo.toml` gates local pairing dependencies behind the `full` feature.
- All HTTP requests use Android’s `HttpURLConnection` through `network/http.rs`. The local pairing path uses separate sockets in Full only.
- No `setRequestProperty` or `User-Agent` override.
- The manifest uses Android’s cleartext defaults for target SDK 36. `network/http.rs` also requires an HTTPS URL. Text requests must go to a host in `HOSTS` and wallpaper images to one in `IMAGE_HOSTS`. No code turns off `HttpURLConnection` redirects, so a server reply can still send a request on to another HTTPS host (*platform default*: Android does not follow a redirect from HTTPS to HTTP).
- No `ANDROID_ID`, advertising ID, `TelephonyManager` or `getDeviceId`.
- The app calls `ContentResolver.query` only for contacts. It sends calendar intents, writes a settings export through `MediaStore` and can copy text to the clipboard. It never requests `READ_CALENDAR` or calls `getPrimaryClip`.

`rust-launcher/tests/check-package.mjs` checks Play APKs and bundles for pairing classes, receiver, strings, native markers and `POST_NOTIFICATIONS`. Gradle builds include only generated Android adapters and resource constants in DEX. Rust uses JobScheduler directly, with `ACCESS_NETWORK_STATE` and `RECEIVE_BOOT_COMPLETED`. The switch from WorkManager to JobScheduler removes the `WAKE_LOCK` permission. Check the final bundle in Play Console.

## 5. Data safety mapping (proposal)

These are proposals, not submitted answers. The owner answers the Console form against the uploaded bundle, the live policy and the current form wording. Definitions are from [Play's Data safety help](https://support.google.com/googleplay/android-developer/answer/10787469), which says collection means transmitting data off the device, and on-device-only processing need not be disclosed.

| Form item | Flows | Proposed answer | Reason |
|---|---|---|---|
| Location: Approximate | N1, N2 | **Collected, optional, App functionality. Not ephemeral.** Shared: yes, as the safe answer | Leaves the device, and Open-Meteo keeps logs 90 days. It is an independent controller, so the service-provider exception does not fit. The "user-initiated action" exception is arguable for picking a city, weaker for the hourly refresh |
| Location: Precise | N2 | No | Play defines precise as under 3 km². Forecast latitude is clamped to −84°…84° before 0.05° rounding; a cell is about 16 km² at 59°N and about 3.2 km² at 84° |
| Contacts | H6 only | Not collected, not shared | On-device. The dialer hand-off is user-initiated |
| Messages, notification content | None | Not collected | On-device |
| App activity: Installed apps, App interactions | S2 only | Not collected | Parem sends nothing and this data left cloud backup. A device transfer goes only to the user's own new phone |
| App activity: In-app search history | H1 to H3 | Not shared | User-initiated, to a browser. The help page says open-web browsing need not be declared for a webview; the same logic applies but is not stated for intents |
| App info: Crash logs | H8, S3 | Not collected | User-initiated through an app they pick. S3 is Google's, not app code. Confirm |
| Device or other IDs | Metadata | No | User-Agent names a model, not a device. IP is unused by the app. Play leaves IP to "particular usage and practices" |
| N3 to N6 | Metadata only | No declaration, policy discloses | Same open call as in the M3-WP4 design note, the owner's decision |
| Encrypted in transit | N1 to N6 | Yes for the audited HTTPS addresses | Historical snapshot; image URLs and redirects can change. Recheck the final build and live list |
| Deletion | S5 | No account. Requests by email | Policy "How to delete your data". The publisher cannot delete third-party logs, and the policy says so |
| Independent security review | None | No | Not submitted for MASA validation |
| Ads, advertising ID | None | No ads; no advertising ID | No ad SDK or ID read in source (section 4). A library could still add the AD_ID permission: check the uploaded bundle's manifest |
| Accessibility API | None | Optional home lock only | `rust-launcher/res/xml/accessibility_service_config.xml` permits click events from Parem’s release and debug packages without window content. The declaration, reviewer instructions and demo video are owner tasks |
| Foreground service | None | Not used | `Manifest` declares a service protected by `BIND_JOB_SERVICE`. No foreground service or `FOREGROUND_SERVICE` permission. Confirm in the uploaded bundle |
| App category, contact, privacy policy | None | Personalization, `info@chaidla.ee` and `URL_PRIVACY` in `settings/table.rs` | Category reasoning is in `docs/play/listing.md` |

## 6. Gaps and suggested changes

Still open: G4's single host, G9 if a paid or ad feature is ever added, G12 and G14.

| ID | Gap | Suggested fix | Cost |
|---|---|---|---|
| G1 | Usage cache and open counts go to Google backup, against the in-app claim | **Done differently:** every prefs file is excluded from cloud backup, and the string is reworded | Small |
| G2 | Weather sheet has no in-app disclosure. Play requires one where data is sent, and the policy's consent basis depends on it. Same for Daily wallpaper | **Done:** the weather sheet states what goes to Open-Meteo. Turning on Daily wallpaper first shows a sheet naming GitHub Pages, Unsplash and Pexels, with Turn on and Cancel (`network.rs`, `daily_wallpaper`) | Small |
| G3 | Contacts toggle jumps straight to the system prompt. Play says runtime requests must be immediately preceded by an in-app disclosure, where one is required. On-device use may not need it; compliance to decide | **Done:** a sheet before the prompt | Small |
| G4 | The wallpaper list is controlled by a third party, so hosts can change with no release and the policy can never be exhaustive | **Done:** the publisher hosts the list in `web/wallpapers.json`, and `network/http.rs` (`image_host`) accepts images only from `images.unsplash.com` and `images.pexels.com`. Limiting it to one image host is still open | Medium |
| G5 | Weather coordinates survive turning weather off, with no in-app removal | **Done:** cleared on turn-off and at home resume, unless the sunrise theme needs them | Small |
| G6 | Coordinates were unrounded | **Clamped and rounded:** forecast latitude is clamped to −84°…84° before both coordinates are rounded to 0.05°. At 84° a cell is about 3.2 km². The geocoder still receives the typed place query; review the final Console declaration against all data flows | Trivial |
| G7 | Listing says "no data collection" | **Done** | Trivial |
| G8 | Backups run without end-to-end encryption on phones with no screen lock | **Moot:** nothing Parem stores reaches cloud backup | Trivial |
| G9 | Open-Meteo's free API is for non-commercial use: "private or non-profit" apps without subscriptions or ads | Parem has no ads, subscriptions, purchases or donations. Recheck the terms before adding any | Decision, only if that changes |
| G10 | The privacy row used to be hidden | **Done** (M2-WP3). See `URL_PRIVACY` in `settings/table.rs` | Small |
| G11 | Pages deploys on merge to `master` (`.github/workflows/pages.yml`), so the URL is not live before that | **Done:** `web/privacy.html` names the publisher and contact and has no placeholders | Trivial |
| G12 | The policy is English only | Add an Estonian version if the app is marketed in Estonia | Decision |
| G13 | A restored phone or imported file restarted weather requests with no action on that phone. The policy disclosed this, but it weakened per-device consent | **Done:** `WEATHER_ENABLED`, `DAILY_WALLPAPER` and `DAILY_WALLPAPER_URL` are in `DEVICE_KEYS` in `prefs.rs`. A transfer drops them, export leaves them out and an import keeps the phone's own switches. `v6.3.1` reads a newer export with both switches off. `web/privacy.html` still describes the old behaviour | Trivial |
| G14 | Notification keys outlive the filter when it is turned off | **Narrowed** (M6-WP18): turning off attempts to release tracked keys the connected listener can reach and forgets successful requests. Unreachable or failed keys remain, as can those of items the user had opened or dismissed; once the filter is on and the listener connects or the list is built, unlisted keys more than 10 min past their due time are pruned. This cleanup depends on those paths running | Small |

Publisher commitments in the policy that need the owner's agreement: reply within one month, delete emails and reports once dealt with, use crash data only to fix bugs, update the page before any release that changes data handling.

The legal bases in policy section 6 are a reasoned choice, not legal advice. Weakest spot: consent for weather and daily wallpaper rests on one-sentence in-app notices.

## 7. How to re-check

Run from the repository root. Review the real bundle as well as the source. These commands do not inspect live wallpaper URLs, redirects or network traffic.

```sh
# Network entry points and settings links
git grep -nE 'https?://|openConnection|setRequestProperty|TcpStream|discoverServices' -- rust-launcher/src
# Manifest and dependency inputs
git grep -nE 'permission|service|receiver|backup|queries' -- rust-launcher/AndroidManifest.xml
git grep -nE 'jni|serde_json|optional|full =' -- rust-launcher/Cargo.toml
# Tracked wallpaper hosts and fallback entries
node -e 'for (const pair of Object.values(require("./web/wallpapers.json")))
  for (const url of Object.values(pair)) console.log(url ? new URL(url).hostname : "fallback")' | sort | uniq -c
# Check the Play bundle after the Gradle release build
node rust-launcher/tests/check-package.mjs play --gradle rust-launcher/build/outputs/bundle/playRelease/*.aab
```
