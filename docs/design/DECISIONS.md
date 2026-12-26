# Product-owner decisions on design open questions

Recorded 2026-10-03 after the design/manager review round, for the Kotlin 6.0
work, with later entries dated. These override the "open questions" sections of
the individual designs. Code names such as `getAppsList` refer to the Kotlin
app on `release/6.3`.

- **M4-WP5 grayscale grant.** Patrick's target: the click happens in Parem. Primary
  is (b) in-app wireless-debugging self-pairing (Android 11+, no cable). Fallback
  for a cable is (a) the WebUSB page; (d) the adb command always ships. Finishing
  the grant turns grayscale on (the "Grayscale" tap was the intent). No static QR
  drawable.
- **M4-WP1 filtered notifications.** Snoozed-key state goes in a second
  SharedPreferences file that export never reads (and is excluded from backup),
  not `noBackupFilesDir`. Implement after M2-WP1 (compileSdk 36). Gate 0
  (sideload + Play Protect check) is an owner device task.
- **M2-WP5 consent.** Show the restricted-settings line to every install source.
- **M3-WP7 e-ink.** No e-ink device is required to merge e-ink changes. Keep the existing light-theme override only when the theme
  pref is unset.
- **M4-WP3 scheduled focus.** A blocked app shows the toast; opening the Focus
  sheet directly is out of scope for 6.0.
- **M4-WP6 Private Space.** Keep `includePrivate` (default false) on
  `getAppsList`. Hide "time limit" on private rows.
  On Android 15 (2026-12-26, owner) a locked space shows only in a search for
  its name, because that version does not tell launchers about Android's
  "hide when locked" setting. From Android 16 Parem follows the setting.
- **M4-WP7 website shortcuts.** Originally chose the first whitelisted browser
  without a chooser and no globe icon. M4-WP36 later changed the routing: use
  the default handler when present; with no default, use the system chooser
  when focus is off, or the first allowed candidate when focus is active.
  M6-WP23 blocks under focus when no allowed candidate is known, including an
  empty or failed candidate lookup.
- **M3-WP4 currency.** The M3-WP4 implementer adds ECB to the privacy-policy
  destinations in the M2-WP3 row.
- **minSdk 29** (Patrick, 2026-10-03): drop Android 7–9 in 6.0 without waiting for
  install data — M4-WP20.
- **Per-app grayscale** (Patrick, 2026-10-03): in 6.0, without the accessibility
  service — Parem-launch trigger plus a session-only UsageEvents check — M4-WP21.
- **M3-WP11 crash reports.** Hand-rolled handler (Option B), no ACRA. Send goes
  through the share sheet only — no hard-coded destination address in 6.0
  (a published address is Patrick's call; add it later if wanted).
- **M4-WP12 onboarding.** Originally dropped the old feature tour and "Tips"
  link. M4-WP57 later added optional grouped feature explanations to onboarding.
  Build followed M4-WP5 so Calm-phone setup entry points existed.
- **M4-WP13 adaptive layouts.** Table-top deferred; it is on M7's deferred list in
  `docs/ROADMAP.md`. Split screen and
  desktop window are manual checks, not emulator legs. WP13 lands after WP20
  (minSdk 29). WP12 applies `content_side_padding` to its own layout.
- **M4-WP14 app shortcuts.** Auto-launch stays king: shortcut rows do not count
  toward single-app auto-launch. When auto-launch is off or suppressed, matching
  shortcuts can still appear alongside one app row. Enter on a shortcut-only
  match launches the shortcut. Roadmap examples become "liked" / "incog".
- **M4-WP15 quick actions.** "remind me" with only a time → labelled alarm, with
  a day → calendar event. Auto-launch is held while the query is any non-empty
  prefix of a quick-action keyword, or a keyword plus anything (changed from 3+
  characters in PR #55). WP15 introduced rotating examples in the empty drawer; v6.0.1
  limited them to the first 20 launch-drawer opens. WP49 added guidance for
  new installs during the first five of those opens, in place of the examples.
  Estonian keywords ship as drafted.
- **M4-WP18 lock fallback.** Accepted as designed incl. settings row + toast
  pointer.
- **UX round (2026-10-04).** The 6.0 DESIGN.md proposal (now under the tag
  `archive/docs-2026-12-09`) was the design system for 6.0. UX-1/UX-2/UX-5 are
  the specs for M4-WP34/WP32/WP35; UX-9 became M4-WP43, not part of M2-WP1
  (blocks 6.0); the rest are M4-WP44..55 with tiers. Its owner decision 5: no
  250 ms commit beat — UX-4 ships only the setting plus the
  TalkBack/touch-exploration gate.
- **Play build without adb pairing (2026-11-05).** Overrides the M4-WP5 decision
  above that in-app pairing is primary, for the Play channel only. An app that
  embeds an adb client to grant itself WRITE_SECURE_SETTINGS risks a Play
  Malware (Elevated Privilege Abuse) finding, and on a new personal account that
  can end the account.
  The `play` flavour grants through the WebUSB page or the adb command. `full`
  keeps pairing for GitHub, F-Droid and IzzyOnDroid. The roadmap's M7 deferred list (was M4-WP65) weighs bringing it back.
- **Restricted-settings line (2026-11-05).** Reverses the M2-WP5 decision above for
  the Play channel: `play` drops the line, because Play installs don't need it and
  it tells a reviewer how to lift a platform control. `full` still shows it.
- **Quiet notifications release and deferred cancellation (2026-11-12, M6-WP18).** Overrides
  the M4-WP1 turn-off question. A listener's cancel is a no-op on a snoozed key,
  and the key swallows every later post from that conversation until it ends.
  Turning the filter off requests immediate release (a 1 ms re-snooze) for
  tracked notifications the connected listener can currently reach. Keys the
  system does not list yet after reboot cannot be released until listed or the
  snooze ends; if no listener is connected the "within 8 h" toast remains.
  The Keep/Dismiss sheet is gone. Opening a quiet-list item or
  "Dismiss all" no longer cancels or forgets the key: Parem records the item's
  `Notification.when`, hides it until the app posts a newer one under that key,
  and attempts to cancel the unchanged item when it comes back at expiry.
- **Held notifications come back once (2026-12-25, owner).** Overrides the
  re-hiding part of the entry above, for GitHub issue #162. An unopened item
  used to return with sound every 8 h and be snoozed again. A post on a tracked
  key as its hold ends is now left in the shade and its key forgotten. The hold
  is 8 h or until a daily time, and Home shows the count under the date. A
  permanent notification for the count was rejected: it would fill the shade
  that Quiet clears.
- **Audit decisions (2026-12-25, owner).** Home text and the system bar icons on
  Home follow the wallpaper (`wallpaper_tone` in `ui/style.rs`), not the theme;
  sheets and pages keep the theme. Add widget stays visible until Widget space
  is full, which reverses that part of v7.1.1. New installs show the status
  bar. A comma before exactly three digits groups thousands in sums too, which
  reverses the calculator's rule from v6.
- **Second audit (2026-12-26).** Widgets resize only in an edit mode that is never
  saved (owner): a swipe that starts on a widget's bar is always a swipe. Lock
  home layout covers the widgets on Home. After a transfer to another phone Parem
  starts without widgets, because Android gives them new numbers. Home first
  takes the text colour that reads well on the untouched wallpaper and adds a layer
  only where neither does (owner). It is judged from Android's public main colours
  and hints alone; the theme decides on pictures that are neither dark nor clearly
  pale. The daily photo and Dim wallpaper On keep their 40% layer. Three digits offer the dialer before web
  search, hidden apps and Focus. Letters in the middle of a name never open an app
  by themselves. A Home shortcut is cleared only for an app this process has
  listed and Android confirms is gone from that profile. Ticked rows stay in place
  until the next search. Gray after a limit needs the Home role. Android 10 keeps
  the fixed 8 h hold and offers no time of day, because it ignores a new end for a
  running hold. Snoozed group summaries are released before their children, and on
  Android 11 to 14 children that Android hid with a summary count as held. After
  Quiet is turned off the listener may stay up to 2 s, only to clear items the user
  had dismissed. The ECB feed also trusts a bundled Sectigo Root E46, which Android
  10 to 14 can lack; check it if the ECB changes its certificate provider.
- **Weather unit (2026-12-25).** Regions that use Fahrenheit see it with its
  letter; everyone else sees the number and a degree sign. Android's own
  regional preference wins where it exists. There is no setting of our own.
- **Languages (2026-12-09, owner).** English is the only language kept complete.
  Every other locale, Estonian and German included, is a community translation:
  it is welcome, it needs a native speaker's review, and no change waits for it.
  A string whose English meaning changes is removed from the other locales so
  they show the English, not a wrong translation. This drops the package that
  would have brought every locale up to the 6.1 English (was M7-WP2).
