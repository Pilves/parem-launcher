# Google Play listing notes

The listing text lives in `fastlane/metadata/android/<locale>/`: `title.txt`,
`short_description.txt` and `full_description.txt` for `en-US`, `de` and `et`,
plus `en-US/changelogs/<versionCode>.txt`. F-Droid reads the files from the
release tag. Patrick updates the Play listing by copying the text into Play
Console.

Limits: Play allows a title of 30 characters, a short description of 80 and a
full description of 4000, counted in Unicode characters including `<b>` tags;
release notes are 500 per language. F-Droid's limits (50, 80, 4000) are looser.
The fastlane files carry no trailing newline. German and Estonian follow the
languages decision in [DECISIONS.md](../design/DECISIONS.md).

## 1. Voice and wording

- **Positioning:** Patrick's "no bullshit minimal launcher": blunt, plain, one
  fed-up person's point of view.
- **Name:** "Parem: Plain Minimal Launcher". "Minimal Launcher" is the head term
  and must stay. "No-Nonsense Minimal Launcher" with the brand runs to 35
  characters, and "Parem: No-Nonsense Launcher" loses "minimal". "Plain" fits,
  carries the voice and is literally true of a text home screen. "No-nonsense"
  goes in the short description instead. The on-device label stays "Parem
  Launcher" (`app_name`). "No Ads" and "Free" stay out of the title because
  Play's best practices forbid deal words there.
- **Voice.** First person, short sentences, no wellness-speak, and it admits
  limits ("speed bumps, not a lock"). The fed-up target is the phone, never
  other launchers, because Play bans comparisons. Feature names such as Mindful
  pause stay, since the app uses them.
- **Word tiers.** "Bullshit" appears on no Play surface: Google's guidance rules
  out profane or vulgar wording. "BS", "crap" and similar are out for the same
  reason.
- **Tagline: "No ads. No accounts. No catch."** "Catch" is a promise a reader
  can test, and it holds: no purchases, no paywall, no account. It translates
  well: "Kein Haken", "Konksu pole". "No-nonsense" stays in the short
  description.
- **"Parem" means "better":** never in a title or short description, where
  "better" could read as a comparison with other apps. en-US ends on "better
  things to do than stare at a phone", which is about your time. The et opening
  ("Parem telefon ei pea olema uus telefon") plays on it, about the user's own
  phone.
- **German** uses Android's own terms (Start-App, Bedienungshilfen, Graustufen,
  Zugriff auf Nutzungsdaten) and "du", which breaks with the formal "Sie" in
  `values-de`.
- **Estonian** uses AOSP's terms ("avakuva", "juurdepääs kasutusele",
  "halltoonid", "juurdepääsetavus"). "Launcher" stays because it is what people
  type. "Ilma jamata" is colloquial, not vulgar. The brand is not inflected:
  "Parema" and "Paremi" would read as the adjective, so the text says "Parem
  Launcheri kaudu" or "launcheri".
- **Formatting.** Only `<b>`, line breaks and `•`, which render on Play and
  F-Droid. Sentence-case headings: ALL CAPS breaks the Metadata policy.
- **Fork credit.** The listing credits "the earlier open-source launcher by
  tanujnotes" and links the repository, but does not name the upstream app: it
  is a live competitor, and Play warns against misleading references to other
  apps.
- Keep “nothing leaves your phone” and “collects no data” out of the listing
  (see [data flows](data-flows.md)). The app has no donation or coffee link.
  Make no general battery, speed or e-ink claims.
  Avoid “app blocker” because Focus guards only launches through Parem.
- **Locale folder.** `de/` works for F-Droid, but Play's code is `de-DE`, so
  `fastlane supply` would need that name. Pasting into Console is unaffected.

## 2. Category and tags

**Category: Personalization.** Google's definition of it names "home screen",
and a launcher is the home screen. Productivity is the alternative: peers that
sell focus and notification filtering use it. Personalization puts Parem among
launchers, where someone already intends to switch.

**Tags.** Maximum five, chosen in Console from Google's list, in this order,
each obviously relevant as Play requires:

1. Launcher / home screen.
2. Digital wellbeing or screen time.
3. Productivity or focus.
4. Minimalism, if it exists.
5. Privacy, if it exists.

## 3. Graphics

Files are in `fastlane/metadata/android/en-US/images/`; keep that layout, which
F-Droid reads.

| File | Actual | Status |
|---|---|---|
| `icon.png` | 512×512 RGBA PNG, the green `>_` launcher icon | Keep |
| `featureGraphic.png` | 1024×500 PNG, "No ads. No accounts. No catch." beside the icon | Keep |
| `phoneScreenshots/01.png` to `06.png` | 1080×1920 PNG, captured from the 6.0 release candidate on 2026-11-06 with fixture apps | Compare each screen with the Rust Play build and replace outdated shots |

These were the files in Play Console on 2026-12-09. The six shots correspond
to numbers 1 to 6 below. Their published captions were "You go first.",
"It answers. Then it stops.", "Everything starts off. You decide.",
"Five seconds to change your mind.", "Notifications wait their turn.",
"Pick the time. Pick the apps." Shots 7 and 8 were never made.

Play requirements: icon 512×512 32-bit PNG with alpha, max 1024 KB. Feature
graphic 1024×500 JPEG or 24-bit PNG, no alpha, key elements away from the edges;
Google advises against pure white, black or dark grey backgrounds. Screenshots
JPEG or 24-bit PNG, 320 to 3840 px per side, longer side at most twice the
shorter, 2 to 8 per device type; recommendation formats need at least 4 at
1080×1920 or larger. Large screens: at least 4, 1080 to 7680 px, 16:9 or 9:16.
Taglines under 20% of the image, no device imagery, clean status bar, alt text
up to 140 characters per graphic.

Upstream branding stays out of all assets.

## 4. Shot list

**Capture setup (all phone shots)**

- **Size:** exactly 1080×1920 (9:16). A stock 20:9 emulator (1080×2400) breaks
  Play's 2:1 limit, so use a 1080×1920 AVD at 420 dpi, or
  `adb shell wm size 1080x1920`.
- Capture the Play release from `:rust-launcher`. Check the installed package
  is `com.parem.launcher` and the edition is Play. The debug label alone no
  longer identifies the build. Full has a different grayscale setup screen.
- **Status bar:** Android demo mode (`sysui_demo_allowed`), full battery and
  signal, no notifications, no carrier.
- **Fixture apps:** no real brands. Install a stub with launcher activities
  named Feed, Clips and News, which also posts the sample notifications. Home
  slots: Phone, Messages, Camera, Maps, Music, Notes, with stock apps renamed in
  Parem if needed.
- **No personal data** and no third-party photos. Use a plain dark wallpaper.
- **Theme:** dark unless stated. Language en-US.
- **Caption band:** 300 px above the screenshot (15.6%, under the 20% limit),
  scaled screenshot below, no phone frame. Surface `#151412`, text `#ECE9E3`.
- **Localisation:** same shots with translated captions.

| # | Screen and state | Caption en / de / et | Alt text |
|---|---|---|---|
| 1 | Home, dark. Six text slots, clock, date, screen-time total. | No ads. No accounts. No catch. / Keine Werbung. Kein Konto. Kein Haken. / Reklaami pole. Kontot pole. Konksu pole. | Dark Parem home screen with a clock, date and six app names as plain text. |
| 2 | Drawer, query `100 eur in usd`, showing the result line with its ECB date, keyboard open. Needs network once for rates. | Apps, sums, alarms. One search field. / Apps, Rechnen, Wecker. Ein Suchfeld. / Rakendused, arvutused, äratused. Üks väli. | App drawer search field showing a currency conversion typed as 100 eur in usd, with the result and rate date. |
| 3 | First run, screen "Calm phone (optional)", all rows untouched. | Everything starts off. You decide. / Alles ist erst aus. Du entscheidest. / Kõik on alguses väljas. Sina otsustad. | First-run screen titled Calm phone, optional, listing tools you can set up or skip. |
| 4 | Mindful pause sheet for fixture app Feed: "Why are you opening Feed?", countdown at 3. | Five seconds to change your mind / Fünf Sekunden zum Umentscheiden / Viis sekundit, et ümber mõelda | Mindful pause sheet asking why you are opening an app, with a countdown before it can open. |
| 5 | Quiet list sheet with four fixture notifications from Feed, Clips and News. | Notifications wait. You don't. / Benachrichtigungen warten. Du nicht. / Märguanded ootavad. Sina mitte. | Quiet list sheet holding four notifications that were moved out of the notification shade. |
| 6 | Focus mode sheet with one weekday 09:00 to 17:00 window and allowed apps Phone, Messages, Maps. | Focus on a schedule. Up to 5 apps. / Fokus nach Plan. Bis zu 5 Apps. / Fookus ajakava järgi. Kuni 5 rakendust. | Focus mode sheet with a weekday schedule and a short list of allowed apps. |
| 7 | Screen-time sheet with the 7-day graph and weekly review card, fixture apps only. | See where your week went / Sieh, wo deine Woche blieb / Vaata, kuhu su nädal läks | Screen-time sheet with a seven-day bar graph and a comparison of this week and last week. |
| 8 | Home, light theme, one generic clock or calendar widget above four slots, one folder. | Light or dark. Widgets if you must. / Hell oder dunkel. Widgets, wenn's sein muss. / Hele või tume. Vidinad, kui vaja. | Light Parem home screen with a calendar widget above a short list of app names. |

**Shot 7 risk:** the weekly card needs two weeks of usage, or it shows "Not
enough history yet to compare with last week". Run the AVD with usage over that
time, or caption the 7-day graph alone. Do not fake the UI: screenshots must
reflect the real app.

**Tablets (optional to publish, needed for large-screen placement):** at least 4
each in `sevenInchScreenshots` and `tenInchScreenshots`, no captions. Portrait
9:16: 1080×1920 at 288 dpi for sw600dp, 2160×3840 at 480 dpi for sw720dp. Shots
1, 2, 6, 7.

**Feature graphic text**, matched with the listing:

| Locale | Line | Alt text |
|---|---|---|
| en-US | No ads. No accounts. No catch. | Parem wordmark with the line No ads, no accounts, no catch. |
| de | Keine Werbung. Kein Konto. Kein Haken. | Parem-Schriftzug mit dem Satz Keine Werbung, kein Konto, kein Haken. |
| et | Reklaami pole. Kontot pole. Konksu pole. | Parem sõnamärk lausega Reklaami pole, kontot pole, konksu pole. |

## 5. GPL attribution

The GPL does not require attribution in a store listing. The full upstream name
is in `README.md` ("How Parem is made", "Credits and licence") and on
`web/index.html`.

What the GPL does require:

1. Licence text with the source: `LICENSE` is present.
2. Section 5(a): prominent notices that the work was modified, with a date.
   README and git history cover this; a dated line in "Credits and licence"
   would make it unarguable.
3. Section 5(d): interactive interfaces display Appropriate Legal Notices
   (copyright, no warranty, how to view the licence). Settings › Licences
   shows them (`licences_notice` in `rust-launcher/res/values/strings.xml`),
   with the Olauncher credit and the GPLv3 URL.
4. Third-party notices, which the crates' own licences require: the same
   sheet lists every Rust crate in the library with its copyright and licence
   text, from `rust-launcher/third-party-notices.txt`. After a `Cargo.lock`
   change, regenerate it with `node tests/notices.mjs` from `rust-launcher/`;
   `tests/notices.test.mjs` fails until then.
5. Section 6: each Play upload needs corresponding source. `release.yml` builds
   the Rust Play bundle from the public `v*` tag. Use the bundle signed
   with the upload key from the `play-<tag>` run artifact. The `play-check`
   artifact is for testing.

## 6. Policy pages

Re-check these at submission; the Metadata policy page carries no revision date.

- Create and set up your app (limits): https://support.google.com/googleplay/android-developer/answer/9859152
- Best practices for your store listing: https://support.google.com/googleplay/android-developer/answer/13393723
- Metadata policy: https://support.google.com/googleplay/android-developer/answer/9898842
- Preview assets (graphics): https://support.google.com/googleplay/android-developer/answer/9866151
- Category and tags: https://support.google.com/googleplay/android-developer/answer/9859673
- Release notes: https://support.google.com/googleplay/android-developer/answer/9859348
- F-Droid metadata: https://f-droid.org/en/docs/All_About_Descriptions_Graphics_and_Screenshots/
