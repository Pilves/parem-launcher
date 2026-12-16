# Google Play listing notes

The listing text lives in `fastlane/metadata/android/<locale>/`: `title.txt`,
`short_description.txt` and `full_description.txt` for `en-US`, `de` and `et`,
plus `en-US/changelogs/<versionCode>.txt`. Patric copies the text into Play Console.

Limits: Play allows a title of 30 characters, a short description of 80 and a
full description of 4000, counted in Unicode characters including `<b>` tags;
release notes are 500 per language.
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
  limits on what Focus can do. The fed-up target is the phone, never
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
  things to do than stare at my phone", which is about your time. The et opening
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
- **Formatting.** Only `<b>`, line breaks and `•`, in the Play description. Sentence-case headings: ALL CAPS breaks the Metadata policy.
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

The English files in `fastlane/metadata/android/en-US/images/` are for the
release that includes Widget space. The [campaign copy](parem-creative-brief.md)
has the social cards and posts. Check availability in each channel before
publishing. The website deploys on merge to master. The Play listing is manual.

| File | Dimensions | Alt text |
|---|---|---|
| `icon.png` | 512 × 512 | White prompt symbol on a green square. |
| `featureGraphic.png` | 1024 × 500 | Parem Launcher. Keep Home short. Three cards fan out behind the green prompt symbol. |

The icon keeps its alpha channel. Use RGB PNG for the feature graphic and
all seven 1080 × 1920 phone shots. Each shot has a short English caption above
the full display. See [Google Play preview assets](https://support.google.com/googleplay/android-developer/answer/9866151)
before adding other formats. Use reviewed translations for localised captions.

## 4. Phone screenshots

Upload in filename order from `phoneScreenshots/`. The middle column is
printed on the image. The last column is for Play Console.

| File | Caption | Alt text |
|---|---|---|
| `01.png` | Keep Home short. | Dark Home with the time, date and four text shortcuts for Phone, Messages, Camera and Calendar. |
| `02.png` | Give widgets space. | Widget space shows a sample agenda and shopping list with a resize handle under each and Add widget below. |
| `03.png` | Convert as you type. | The search field shows 5 km to mi and the result, 3.106856 miles, above the keyboard. |
| `04.png` | Hold for the menu. | Holding the Home background brings up Widgets, Focus for 25 min and Settings. |
| `05.png` | Pause for five seconds. | Mindful pause asks why you are opening Feed and offers Go back while the countdown runs. |
| `06.png` | Pick your Focus apps. | Focus mode has two allowed apps selected and options to start a session or set a schedule. |
| `07.png` | Pin a widget to Home. | Light Home with a sample agenda above four app names. |

### Capture record

Captured on 16 December 2026 from the [Play bundle built for the menu change](https://github.com/Pilves/parem-launcher/commit/d36ebf1b84d7ab9c07d52e1abdd7411421d32910).
The source tree matches master at `520e98ac`. The universal test APK used
the release ID `com.parem.launcher` and a temporary test signature.

- Android 14 AOSP emulator, English, portrait, 1080 × 1920 at 420 dpi, gesture navigation, Large text and plain wallpaper.
- Use Android demo mode to clear notifications. Keep the clock and battery consistent within each capture.
- Pin Phone, Messages, Camera and Calendar. Use a test app named Feed for the pause. The agenda and shopping list are sample Android widgets provided by a test app. Parem hosts them. It does not ship them.
- Use the dark theme for 01–05 and the light theme for 06–07. Move the agenda to Home for the last shot.
- Keep the 900 × 1600 display centred at y = 279 beneath the caption. Preserve the full UI and navigation area.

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
   (copyright, no warranty, how to view the licence). Settings › About Parem Launcher › Licences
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
