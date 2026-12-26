# Changelog

## [Unreleased]

## v7.2.0 — 2026-12-26

- Quiet notifications brings a held notification back once. When its hold ends it stays in the shade. Before, one you had not opened came back with its sound every 8 hours and was hidden again.
- Home shows how many notifications are held, as in “Held notifications: 3”, also with Clock and date off. Tap it to open the Quiet list. On a full Home it stands beside the date, so it never hides or moves a shortcut. It updates within seconds when held notifications return.
- Quiet notifications › Rules › Bring back returns held notifications at a time of day you choose instead of after 8 hours (Android 11 or later). It follows the phone's 12- or 24-hour clock.
- Turning off Quiet notifications or allowing an app brings back grouped chats and mail on Android 11, 12 and 14 too. Before, they could stay hidden until their hold ended.
- On Android 10, which cannot bring notifications back early, they stay in the Quiet list, and Parem says that some stay hidden until their hold ends.
- Notifications you opened or dismissed in the Quiet list no longer stay in the shade when you allow their app or turn the filter off. Notifications that came back stay in the shade after Parem restarts.
- Typing three digits that match no app, such as 112 or 911, offers to call. During Focus this also works when Focus blocks the matching app.
- Home no longer stays blank on Android 14 when you press Home while an app is starting.
- Home uses dark text on pale wallpapers and light text on dark ones, whatever the theme. The theme decides on pictures in between.
- Home dims a wallpaper when its colours suggest that the text would still be hard to read. Other pictures stay as they are. Settings › Appearance › Dim wallpaper offers Automatic, On and Off, and keeps the choice you had saved.
- Add widget stays under the last widget in Widget space until you have six.
- New installs show the status bar. Existing installs keep their setting.
- A comma before exactly three digits groups thousands in sums, as it already did in conversions: 1,200/3 gives 400, not 0.4.
- App limits and its Add app list use the names you gave your apps.
- A swipe up that starts on the first-run tip opens the app drawer. Before, the tip swallowed the swipe. The tip now reads “Swipe up from the middle for apps”, because Android uses swipes from the bottom edge itself. Swipes that start on the Undo message work too.
- Swipes that start on the clock, date, screen time or the number of held notifications work like swipes from the background. Taps and holds on them do what they did before.
- Only the date text opens the calendar. A tap or double tap beside it counts as the background again, as in v6.3.1.
- The first-run tips also show while Home still offers “Make Parem your home screen”, so people who chose Not now see how to open the apps.
- Gesture letters drawn narrower than they are tall are recognised more often, most of all O and N. An N may start down the left side, and an unfinished O no longer opens the app for L, V or A. The line you draw is even, without dots.
- Tapping an item in the Quiet list opens its app when the notification itself has nothing to open. If the app cannot be opened either, Parem says so and the item stays in the list.
- Quiet notifications › Rules › Allowed apps no longer lists the default phone and SMS apps. They always alert, and the list now says so.
- Make silent opens App info for the work copy of a work-profile app. Before, it opened the personal copy's notification settings.
- Quiet notifications setup says that only new notifications move to the Quiet list and where to find the list in Settings. The sheet shown without notification access no longer says that access was lost.
- Mindful pause is in the Calm menu of every personal app: hold an app in the app list, tap Calm, then Mindful pause. It no longer needs a time limit or usage access first. Searching for "mindful pause" leads to App limits in Settings.
- Uninstalling an app also removes its shortcut from Home, also with a work profile, a clone or Private Space on the phone. Before, the name could stay and say App not found.
- When a work profile is removed, or a clone on Android 14 and later, its apps leave the list at once and its shortcuts leave Home.
- Shortcuts to work apps have the same dot on Home as in the app list. Android 15 and later name a clone as Clone.
- Edit folder lists apps that are hidden or no longer installed, so you can untick them and free their place.
- The mindful pause and the limit warning use the name you gave an app in the app list.
- Settings › App list & search › Search history offers Clear history again when there is something to clear.
- App search lists the closest matches first: names that start with what you typed, then later words, then initials, then letters inside a name. Typing “ma” and pressing Enter opens Maps, not Gmail.
- Letters found only inside an app's name no longer open that app by themselves. Initials still do.
- With contact search on, Enter opens the first app in the list. Tap the contact line to call, or press Enter when nothing is listed. A contact whose first or later name starts with what you typed also keeps a single app from opening by itself.
- Typing a sum that starts with a bracket, a minus or a decimal point no longer opens an app after the first digit.
- The calculator accepts × and ÷ and an equals sign at the end, as in 6×7 or 2+2=.
- Phone numbers written with hyphens, dots, brackets or a slash, such as 555-1234, 030/1234567 or +1 (555) 123-4567, offer Call. They were calculated or sent to web search. Calling a contact keeps a # in the number.
- A list inside a widget scrolls again when Widget space or the widgets on Home are taller than the screen. It moves to its end first, then the page scrolls.
- Widget space closes on slanted sideways swipes too. Before, one at 30 degrees or more did nothing.
- Swipes that start on the bar under a widget now move the page and never resize. To resize, tap the bar and choose Resize widgets, then drag the bars. Tap a widget or press Back when done.
- Lock home layout also locks the widgets on Home, and none can be added or moved there until you unlock it.
- On Android 14, widgets with their own setup screen can be added again. If a setup screen does not open, Parem says so.
- The widget picker shows app names instead of package names, has a title, lines up its rows, and no longer closes and reopens while loading.
- With TalkBack, touching a widget finds the buttons and text inside it instead of one item called “Widget”. The numbered handle still opens the widget's options.
- When a widget does not fit on Home, the message also suggests making a widget shorter. Widget space says why nothing can be added once you have six widgets.
- After a phone-to-phone transfer, Parem starts without widgets instead of showing the wrong ones.
- If a widget setup was interrupted, for example by a restart, Parem says so and tells you to cancel it before adding widgets.
- Screen time after midnight is no longer counted twice when an app was open across midnight, and is no longer lost for apps with several screens. The total on Home, the app list, the graph and app limits were wrong.
- The 7-day graph includes the evening part of an app you kept using past midnight. That time was missing from the day before.
- The daily average in the screen-time sheet covers only the days since the first recorded use and counts today as the part that has passed, so it is no longer too low on a new phone or early in the day.
- In Arabic, Hebrew and other right-to-left languages, tapping a bar in the screen-time graph selects that day instead of the opposite one. Typed sums and phone numbers read in the order you typed them, and texts in menus and Settings follow the page direction.
- The 7-day graph shows “<1m” for very little use, keeps day names apart, uses your app names and reads correctly in TalkBack. Searching for “screen time” opens it. The permission row is now called Usage access.
- The usage access screen says everything the access is for: the total on Home, the weekly graph and review, app limits, sort by usage and per-app grayscale. It used to mention only app limits.
- Screen time in the setup steps opens the weekly screen-time view once access is on. It opened App limits.
- Settings › App list & search always shows Sort apps by usage. Without usage access it reads Needs access, and a tap explains why.
- After Parem restarts, Home shows the screen time saved earlier today instead of 0m while it counts again. A failed count no longer resets it to 0m.
- Focus messages start with how to end it. Focus for 25 min says when only calls work because no apps are allowed, and a blocked app no longer interrupts you while you type.
- An allowed Focus app from a locked Private Space is no longer dropped when you choose another app.
- Setting the clock back by several hours or a day no longer keeps a timed Focus session running.
- Apps you have uninstalled no longer use up places in Focus › Allowed apps or count as selected.
- Changing a Focus schedule or turning it on again takes effect at once, even after you ended the current window early. Saving it unchanged keeps the pause.
- With usage access turned off, you can still see and clear app limits in Settings › Calm › App limits or by holding the app. The usage access sheet now says what happens to limits without it.
- The App limits row no longer counts uninstalled apps.
- The app menu shows Grayscale as On only when it can work. If something is missing, it says Set up and offers the missing step or turning it off for that app.
- Setting up grayscale from an app's menu carries on with that app once the access it needs arrives, instead of stopping or opening the settings for the whole phone.
- Per-app grayscale and gray after a limit end when you switch to another Home app. Before, the phone could stay gray. Gray after a limit works only while Parem is the Home app, and Grayscale settings say so.
- After you turn color back on in Android, the next Focus session or marked app turns the screen gray again, and your own color correction type is kept.
- The grayscale gesture works the first time after color was turned back on from the notification shade.
- The Grayscale row in Settings shows the right state straight after setup.
- Weather shows Fahrenheit with its letter, such as 37°F, where the phone's region uses it. Elsewhere it still shows 3°. On Android 14 and later, the temperature unit in Android's regional preferences decides if you have set one.
- City search for weather uses your phone's languages and English, so Москва, Wien, Warszawa, 서울 and 東京 find the right city when that language is on your phone. It lists an exact name first. If no larger place matches, it suggests the English name.
- Choosing English (United States) only for Parem no longer switches the weather to Fahrenheit.
- Daily new wallpaper keeps the current photo until the next one is ready, also when you change the theme, save battery or the list of photos cannot be reached. Before, a plain colour or the photo for the other theme could stay for hours.
- Sunrise/Sunset says which fixed times it uses until you set a weather place.
- Daily new wallpaper and Use black wallpaper say that they change both the home and lock screens. Turning daily wallpaper off leaves the last photo in place.
- After a failed weather request, Parem tries again after 10 minutes when you return to Home. Before, it could take 30.
- Currency conversion works again on phones with Android 10 to 14 that lack the ECB's new root certificate. It no longer says it is offline when a download fails for another reason, and with no saved rates it tries again after 30 seconds instead of 10 minutes.
- The optional Calm pages in setup have a heading again, and Set up Calm ends with Done. Before, only Back left that page. Back closes the Feature guide first instead of ending setup.
- Set as default home and Make Parem your home screen open Android's Home app settings when Android no longer shows its prompt. After "Don't ask again" they did nothing.
- In the light theme, text fields show their line and cursor, app lists show the pressed or selected row, and pickers and menus show their lines and scrollbar. They used colours meant for the dark theme.
- The double-tap lock consent says to find Parem Launcher in Android's list, and that Android shows its full control warning for every accessibility service.
- Crash reports now says what it covers: Parem saves a report when its own code hits an internal error, and closing the report deletes it. The title no longer says Parem crashed, because it can keep running after such an error.
- Import settings says what a settings file leaves out, and that it includes your weather city and its coordinates. A file from a newer Parem says to update Parem.
- Contact search no longer says Android won't ask again when you only closed the permission prompt.
- The Feature guide row in setup is readable in Estonian. Hebrew texts now appear; before, Parem showed English on phones set to Hebrew. A wrong Japanese “Not now” and a wrong “Unable to open app” message in 16 languages show in English until they are translated.
- Settings changed after opening Parem from its app icon, Google Play or App info now show and apply when you press Home. Before, new shortcuts, widgets, limits or a Focus session could be missing until Parem restarted, and a later edit on Home could overwrite them.
- Importing settings from a file without a weather city keeps the city on this phone when Weather is on. Before, the temperature disappeared while Weather still said On.
- Align at bottom stays on when you import or transfer settings before making Parem the home app.
- Settings and setup keep their scroll position when the screen rotates or the system theme changes, and turning a tablet with a menu open no longer squeezes the page behind it.
- Import settings and Choose font file show a message when the phone has no app to pick a file. Before, nothing happened.
- Settings › Appearance › Daily new wallpaper offers Source as soon as the first photo is set, without restarting Parem.
- Without a search app, web searches open in your browser, and the Search gesture opens Parem's own search.
- Search finds the settings pages by name, such as Gestures or Backup & Android.
- Conversions accept 1,234.56 and 1,000,000, and units written as km/h, m/s, °C and °F.
- The date on Home uses the order of your language, such as Fri, Dec 25 in US English. In Persian and Saudi Arabic it no longer shows the wrong month.
- With Status bar off, the bar stays hidden when a menu opens. On Android 10 it also hides again after the shade or another app.
- App pickers and the weather sheet keep results visible above the keyboard at large text sizes. While you search, matches come before the apps you have ticked. Ticking an app leaves it in its place in the list, and TalkBack says the app, its state and how many are selected.
- With a screen reader or keyboard, the focus moves to the shortcut you added or changed, or to Undo. Screen readers can run every left and right swipe action from Home and hear how many apps match in the app list.
- Settings rows give long labels more room, and text fields in menus line up with the title and buttons.
- On Android 10, menus run under the navigation bar, so its buttons stay visible in the light theme.
- Tapping the time opens another clock when the one Parem picked by itself is gone.
- A swipe right after a tap is a swipe again. It used to count as a double tap.
- Recent shows the right app when one app has several icons, and cancelling Android's question about paused work apps no longer counts as an open.
- With a Private Space and another home app, Parem can search the web again. Back leaves Parem when you opened it from another launcher.
- On Android 15, a locked Private Space no longer shows at the end of the app list. Search for “private” to find and unlock it. Android 16 and later follow Android's own hide setting, as before.
- Archived apps show their icon and can be uninstalled from Manage app.
- The app list no longer asks the phone's autofill service to read the screen.
- The names you gave apps also show in the Quiet list, Gesture letters and Double tap.
- GitHub version: the usage access sheet explains the greyed-out switch on Android 15 and later.

## v7.1.3 — 2026-12-25

- Settings › About Parem Launcher starts with Send feedback. It opens Parem's Play Store page in the Play version, where testers can write to the developer privately, and a new GitHub issue in the GitHub version.

## v7.1.2 — 2026-12-19

- Quiet notifications lets missed-call notifications through, as it already did for calls. The App rules hint now says where to find the Quiet list in Settings.

## v7.1.1 — 2026-12-17

- Once Widget space has a widget, Add widget and Move from Home… leave the page and appear when you hold the empty page, together with Settings. The page always ends in space to hold, even when full. Holding a widget opens only its own options. On an empty page they sit at the bottom, only as wide as their text, and a swipe that starts on them moves the page instead of opening them.

## v7.1.0 — 2026-12-16

- A swipe that starts on a widget no longer opens the widget. On Home it works as a swipe from the background, such as up for the app drawer, and on Widget space a sideways swipe returns to Home. Widgets with a list that can scroll that way still scroll.
- App alignment shows Center as the current choice when Home is centred. It showed Left and ticked nothing.
- Settings opens on seven topics, each with a line naming what is inside, and every setting is two taps from the top. The device-admin lock moved to Settings › Gestures.
- Moving a widget to Home from Widget space checks for room, as adding one does. When it would not fit, Parem shows the same message and leaves the widget on Widget space.
- Widget space shows Move from Home… whenever Home has a widget, so every Home widget can be moved off even when Home cuts it off.
- In landscape, long press and swipe up work again in the empty space below a Home widget.
- Screen readers can read every licence notice under Settings › About Parem Launcher › Licences.
- Hold Home for Widgets, Focus or Settings. Menus show up to three actions at a time. Tap Add shortcut to choose an app, website or folder. Hold an app in the drawer to manage it. Search still jumps straight to a setting and Back returns to the query.
- On-phone pairing for grayscale works again in GitHub builds. Start pairing under Grayscale › On this phone did nothing in v7.0.0 and v7.0.1.
- First-run setup no longer offers the mindful pause and double-tap lock steps. Both stay in Settings.
- Back closes the app drawer, Hidden apps and app pickers again, even when the search field has text, as in v6.3.1.
- A web link or search blocked by Focus shows the same message as a blocked app, including when Focus ends and how to override it.
- Adding a widget no longer gets stuck when the widget's setup screen reports a different widget ID. The add finishes, or it is cancelled and its reserved slot released.
- Weather and daily wallpaper stay off after a phone-to-phone transfer, and importing settings keeps this phone's own weather and daily wallpaper switches. Settings exports no longer include them.
- Turning on Daily new wallpaper first explains which sites the phone contacts. Wallpaper photos are only downloaded from images.unsplash.com and images.pexels.com; a list entry on any other host gets the fixed fallback photo.
- E-ink devices without a saved theme store Light the first time Parem starts, so scheduled jobs, the theme sheet and exports agree with the screen.
- Settings › About Parem Launcher includes Licences. It shows Parem's copyright, the GPLv3 notice and link, the Olauncher credit and the licences of the Rust libraries Parem includes.
- German shows the consent text for double-tap lock, Quiet notifications and contact search in English until a reviewed translation exists.
- Long press Home to open Widget space, a scrollable page for widgets. Move widgets between Home and Widget space without setting them up again, or assign a left or right swipe to open it.
- Widget space uses two columns on wide screens. Tap a widget’s handle to choose a height, drag to resize or hold before dragging to reorder. Choose a light or dark background for a hard-to-read widget. The picker can show an app icon when its widget preview is unavailable.

## v7.0.1 — 2026-12-16

- Menus show their actions together with a short slide and fade. Long menus keep a slim scrollbar visible and scroll clear of Android’s navigation buttons. Time pickers, settings highlights and gesture feedback also settle sooner.
- Home now switches to the scheduled light or dark theme when you return, even if Android delayed the background update.
- With “Auto show keyboard” on, swiping up starts the keyboard while the app list loads. On Android 11 and later, the keys rise into place with a shorter slide. The app list skips its static edge shading to draw sooner on the first swipe.
- Home shortcuts take taps only on their label again, as in v6.3.1. A double tap beside a shortcut no longer opens the app.
- A number followed by words in Cyrillic, Greek, Chinese or another non-Latin script no longer reads as a unit conversion, so a single matching app opens automatically again, as in v6.3.1.

## v7.0.0 — 2026-12-15

- Both the Full and Play editions now run the Rust launcher. You can update directly from v6.3.1 through the same distribution channel. Home keeps its single screen and shows the original notice when shortcuts don’t fit.
- New optional crash reports include the app version, time and a technical trace. They omit the phone model, Android version and error message. You still decide whether to share a report.
- In the Rust build, searching for a widget keeps the full Home layout available. The setup guide keeps your scroll position when a topic expands. Typing on a hardware keyboard opens search with the first letter in place, and a second finger cancels a pull to close the drawer.
- Dragging a widget’s resize handle now shows the widget and Home shortcuts moving together. Responsive widgets can adjust their contents during the drag. Releasing saves the size without rebuilding Home.
- Widget updates continue when you open Parem from its app icon and then press Home.
- In the Rust build, “Add another app” opens the time limit picker directly. Leaving the launcher cancels pending search launches and closes menus that show private apps.
- The Rust launcher skips weather requests when the date line is hidden. It refreshes screen time when you return to Home and at day changes, without querying usage every minute while Home sits idle.
- The Rust launcher keeps Home above the navigation bar on Android 10 and 11. You can return from the drawer and start another search on a hardware keyboard, including after using the touchscreen on Android 16.
- Settings in the Rust launcher updates only the rows that changed. Turning off icons frees cached images, and leaving the drawer stops pending shortcut reads.
- Hidden apps are no longer offered when you choose an app for a home slot, a swipe, double tap or a gesture letter. An app you hide where it already sits stays there.
- The drawer calculator can handle deeply nested expressions without overflowing the stack. Rust now handles gestures, search, home and widget layout, focus, screen-time calculations and settings validation.

## v6.3.1 — 2026-12-10

- Keep the Large text size on a new install that Android restored from a cloud backup. It started at Default.
- The setup guide names the Font setting where it still said bold font.
- Search: very small unit conversion results (such as 1 B in GB) use a decimal point in every language. Some languages, Estonian and German among them, showed a comma there.
- Searching for settings in the app list offers or drops "Sort apps by usage" right after you grant or revoke usage access.
- In landscape, the home clock follows 24-hour mode: 13:05 showed as 1:05.
- The mindful pause and the limit warning for the clock and date shortcuts show the app's real name where they said Clock or Calendar.
- The battery percentage is correct on devices that report charge on a scale other than 100.
- Free a widget's old view when you move widgets between above and below the apps.
- Gesture letters: a letter with no app says "Not set" through the app's text resources, and the remove button is easier to tap and named for screen readers.
- On e-ink screens, rows in the app limits sheet and the mindful pause's Open row show the same tap feedback as other sheets.
- Closing the Focus sheet also closes the days picker of a schedule window.
- Stop writing app package names to the system log during screen-time checks.
- In the first ten days, the daily wallpaper no longer repeats a picture after the clocks go forward.
- Exported settings leave out an unused leftover setting from older versions.
- Weather and city search treat an unexpectedly large reply from the weather service as a failed fetch.
- The weather sheet looks like the other sheets: rounded top, drag handle, the same text styles.

## v6.3.0 — 2026-12-09

- Choose Parem's font in Settings: Light, Regular, Condensed, Serif, Monospace, or your own font file (TTF or OTF). The Font row replaces the Bold font switch; if you had Bold on, you now have Regular, which is the same text.

## v6.2.2 — 2026-12-08

- Pause per-app grayscale checks while the screen is off and resume them when it turns on. Launching an app also skips the grayscale list lookup when no apps are marked.
- Limit the memory used by screen-time history to the days needed for the two-week review.
- Keep hidden apps out of the app list whichever way it loads, and keep an app picker's hidden apps when its list reloads.
- Keep the previous swipe or double-tap action when you back out of choosing an app for it.
- Show a message instead of doing nothing when Android has no usage-access or accessibility settings screen to open.
- Close the mindful pause and the limit warning together with the screen they opened from.
- Keep a widget's height when you swap it for another one.
- Show the whole crash report before you decide to send it.
- Search: dial numbers that start with +, give -2^2 as -4, never show -0, and read "1,500 km" as fifteen hundred like currency amounts.
- Pairing to mark an app for grayscale, or to repair grayscale access, no longer turns grayscale on for the whole phone.
- Importing settings during Focus keeps the session's allowed apps and schedule.
- Start the theme schedule and the daily wallpaper right after a settings import or a restore, and bring back hidden notifications from apps the import allows.
- Round the temperature to the nearest degree, and refresh the weather after the clock is set back.
- Refuse oversized daily wallpaper downloads, and fail one wallpaper update instead of the launcher when an image is too large to decode.
- Use less memory for app icons and icon packs, and free an icon pack when you switch away from it.
- Do less work for each new notification while notifications are hidden, and load screen time a little faster on busy days.
- Stop writing a debug line to the system log on every screen-time check.
- A work-profile or Private Space copy of an app with a time limit keeps its mindful pause but gets no limit warning, since Parem can't read that profile's screen time. Its app list row no longer shows the personal copy's time.
- The USB grant page keeps its key in memory only, deletes the key earlier versions stored in the browser, and gives up its USB permission when it finishes.
- Check for app switches for per-app grayscale on a background thread, so the once-a-second check never holds up Home.

## v6.2.1 — 2026-12-02

- Open the keyboard again when the app list or an app picker opens, rising as the list fades in. It mostly stayed closed in the app list since 6.2.0 and in pickers since 6.1.0.

## v6.2.0 — 2026-12-01

- Open the keyboard reliably when the app list is opened right after returning home.
- Show today's screen time on home after Parem restarts within a minute of the last refresh.
- Do less work on each keystroke when searching the app list.
- Use less memory when setting a downloaded wallpaper and after closing menus.
- Keep home screen widgets loaded when returning from the app list or settings.
- Hide notifications again when Quiet notifications is turned off and back on without restarting the phone.

## v6.1.0 — 2026-11-14

- Shorter first-run and guide text.
- Prevent rapid taps from changing the next app in multi-select pickers.

- Make widgets easier to find with app grouping, search and size labels.

- Clarify app assignment and hidden-app management pickers, including gated Open for hidden apps.

- Avoid enumerating orphaned widget IDs on every ordinary return home.
- Clarify grayscale restore guidance and correct an Estonian schedule hint.
- Make app selection easier to search and review before saving.
- Explain when lost access prevents a grayscale restore or an app-limit check.

- Refresh screen time after the device clock moves backwards.
- Close grayscale and quiet notification sheets when their screen is dismissed.
- Cancel widget configuration without adding or replacing a widget.

- Show unavailable widgets as removable placeholders instead of opening empty bind dialogs.
- Prevent invisible-only home, folder and website labels from creating inaccessible slots.
- Protect quick-action prefixes and settings searches while allowing matching app-name prefixes to auto-launch.
- Use Large text for fresh installs and call the 1.0 setting Medium.

- Preserve picker checkbox accessibility after filtering and recycling rows.
- Reject unsafe or invalid settings imports without changing existing preferences.
- Apply Focus, app limits and mindful pause to the default date, clock and Digital Wellbeing launch paths while preserving the camera gesture and other documented exceptions.

- Limit new folder, home-slot and website labels and keep long home labels within two lines.
- Clarify the selected swipe app, reject non-web shortcut schemes, debounce home setup and align picker search.
- Avoid repeating unchanged first-run tip layout work when returning home.
- Add Estonian and translate newly added launcher guidance and settings in existing locales.

- Show the correct default-home settings row after checking the current role.

- Announce single-choice sheet rows as checked radio buttons without misleading On/Off states.
- Dismiss first-run tips when the drawer or Settings is opened by any route.
- Remove unused settings views and drawer animation resources.
- Keep picker actions visible while scrolling long app lists.
- Show the number of selected apps in folder and Focus picker rows.

- Retry a daily wallpaper after its download or application fails.
- Add 25-minute Focus and manual grayscale quick actions to the home menu and gestures.
- Guide new users with independently dismissed home tips and a short, static drawer search tip.
- Use checked choice sheets for settings, toggle the keyboard in one tap, and show access and app-limit state.
- Organize settings into Calm, Home screen, Search, Gestures, Appearance and Backup and about.
- Correct the quiet-notification access disclosure and snooze-return guidance.

- Make drawer dismissal deliberate and navigation transitions seekable.
- Show current choices consistently in sheets and use one scrolling list in app pickers.
- Keep web searches and links closed during Focus when no allowed receiving app can be identified.
- Close lock consent when its owning screen leaves the foreground.

- Bring hidden notifications back to the shade at once when their app is allowed or quiet notifications are turned off, which no longer asks Keep or Dismiss. Show a new message in the quiet list when its chat was opened or dismissed there, instead of losing it, and keep the quiet list after a restart.

## v6.0.2 — 2026-11-11

- Recover stale app launcher entries in their original profile without duplicate crash reports.
- Find Private Space by searching its name, then tap or press Enter to unlock or open it; respect Android’s hide-when-locked preference.
- Remove an app from the drawer as soon as its uninstall from the drawer finishes, instead of keeping it listed on some phones until a restart.
- Scroll app pickers back up when dragging down in the list, instead of closing the folder, focus mode, quiet list or app limit sheet.

## v6.0.1 — 2026-11-06

- Stop showing search examples in the empty drawer after 20 opens.

## v6.0.0 — 2026-11-06

- Retry locally discovered wireless debugging connect ports when stale entries refuse the connection.
- Exclude Android screensaver activity from screen-time totals and app limits.
- Keep home widgets and app slots clear of the clock without counting the top inset twice.

- Show one translated add-app hint for empty home slots and hide empty slots when the home layout is locked.
- Align the portrait drawer search bar with the app list.
- Add quieter transitions and press feedback throughout onboarding, settings and sheets.

- Keep drawer Enter responsive while results load and keep hidden-app search tips consistent.

- Wait for the current drawer search results before handling Enter.

- Keep picker and hidden-app searches off the web, and limit weather latitude to 84 degrees before rounding.
- Reject malformed settings imports before replacing preferences, erase search history when imported settings turn it off, and restrict saved links to web addresses.


- Keep first-use and default-home prompts clear of landscape widgets.

- Align landscape screen time with the home app column.

- Start the mindful-pause countdown after the sheet begins drawing, so time spent preparing the sheet does not shorten the visible pause.

- Show landscape first-run tips only during first use, without overlapping the default-home prompt.

- Add draft translations of permission disclosures for the shipped locales; native review is required.

- Translate the German capture screens and consent disclosures.

- Use the green Parem icon across launcher and store assets.

- Fixed: tapping the "Swipe down for" value in Settings shows its picker instead of hiding the whole row.
- Android cloud backup no longer copies Parem's settings, usage counts or weather place. Use Export settings to move them; phone-to-phone transfer on Android 12 and later still carries them.
- Daily wallpaper reads its list from Parem's own site instead of the upstream author's gist, and a blank list entry falls back to the built-in picture.
- Weather sends coordinates rounded to the nearest 0.05 degrees, says so in its sheet and credits Open-Meteo. Turning weather off removes the saved temperature and, unless the sunrise and sunset theme uses it, the place.
- Settings links to the privacy policy and the project page.
- Two builds: the Google Play version grants grayscale from a computer only; GitHub and F-Droid builds keep on-phone pairing.
- The Google Play version no longer shows the sideload-only "Allow restricted settings" hint.
- Contact search explains what it reads before Android asks for the contacts permission.
- Quiet notifications never hides Android Settings, system or error notifications. Its disclosure button and the per-app grayscale prompt now ask you to agree.
- Limit warnings and the mindful pause put Go back first, with Open dimmed below it. Ending focus early asks through the same countdown. Any installed app can get a limit from Add another app, and Pause only pauses an app with no time limit.
- Durations follow the phone's language. Left and Right mean what you see under right-to-left languages. Arabic and Persian digits work in search. App names stay readable inside right-to-left text.
- Folders can be edited, and a folder made from an occupied slot starts with what the slot holds. Same-name widgets show their size in the picker, and debug builds are labelled Parem Debug.
- Search tips say what Enter will do, and tapping a call or web tip does it. Errors read in plain words, including a failed city search. Contact search points to app settings once Android stops asking. Swipes are turned off by choosing None instead of a hidden long-press, and more prompts are sheets.
- Guard against delayed touch delivery turning a swipe into a home long-press; a synthetic delayed-touch test passes, while the cause of the observed drawer failures remains open.
- Privacy wording in usage access, crash reports, the lock service, device admin and quiet notifications now says exactly what is read, kept and sent.

## v6.0.0-beta.2 — 2026-10-16

- App-picker search keeps the first matching rows above the keyboard, including in Focus mode.
- Landscape Settings now includes App limits, Focus mode, Grayscale and quiet-notification controls.

- Drawer suggestions stay below the search field instead of overlapping typed text, including with large fonts.

- App limits and Focus mode use the available tablet window width while retaining sheet width limits.

- Widgets on Android 12 and later receive their actual size list instead of legacy minimum and maximum dimensions alone.

- Settings, drawer and sheets use a warm monochrome palette with moss-teal actions, clearer type and tablet sizing; home keeps monochrome wallpaper text. E-ink stays monochrome.
- Wallpaper dimming can be controlled independently of daily wallpaper.
- Remove the inactive legacy lock toggle from landscape settings; the working lock controls are unchanged.

- Remove the unfinished per-slot swipe-up binding; swiping up on any home slot opens all apps. Existing backup values remain transferable.

- Preserve home slot names when an installed-app lookup fails; record recovered failures in opt-in crash diagnostics.
- Settings has a "Hidden apps" row showing how many apps are hidden; tapping it opens the list (the title tap still works). Hiding an app keeps you in the drawer with a short confirmation instead of a Settings dialog, and a search that matches only a hidden app offers "Not in the list? Check hidden apps" (never naming the app, and not while Private Space is locked).
- Battery: the per-app grayscale watch ticks every 5 s instead of every second while the screen is off, home re-renders on battery changes only when the battery % is shown, and the quiet-notification filter no longer parses its allowlist for notifications it never hides
- Fixed: the empty-home long-press menu opens fully expanded in landscape on phone and tablet, so Settings is reachable without dragging the sheet up.
- Adding a widget no longer hides home apps silently: a widget that would push an app off screen is refused with a message (like the apps-count picker), any apps the fitting pass still has to hide are named in a message, and the home column re-fits when the system-bar insets change so no slot ends under the gesture bar.
- Smaller release APK and a lighter cold start: WorkManager no longer initialises on every launch, build-tool leftovers are no longer packaged.

## v6.0.0-beta.1 — 2026-10-16

- Fixed: with a fixed Dark or Light theme that disagreed with the system dark mode, home could render invisible text and rebuild itself in a loop (only the wallpaper visible); the text-size step no longer overrides the activity's theme configuration, and the theme-check retry cap now survives recreate()
- TalkBack reads every settings row once as label, role and state, section titles are headings, and settings rows, sheet rows, limit rows and the info icon are at least 48dp; the drawer search field says what it is, "No apps found" is announced, app-limit rows name their app with usage and limit, the focus picker says why a sixth app will not tick, and the mindful-pause "Open" row is announced when it becomes available.
- Every launch route now runs the same gate: double-tap "Open app", opening a notification from the quiet list, website shortcuts, omnibox web search / "!bang" / no-results search and the search gestures all honour Focus mode, app limits and the mindful pause (web opens are gated on the browser that receives them; under Focus with no default browser, the first allowed browser opens instead of the chooser).
- Fixed: with the System default theme, toggling system dark mode restyles the launcher at once; the hidden-apps list, a pending gesture-letter assignment and the screen-time graph now survive process death and rotation.
- Fixed: the Focus "allowed apps" picker now lists hidden apps and unlocked Private Space apps, and saving keeps allowed apps the picker could not show instead of silently blocking them.
- Fixed: the weekly review weighs today by the hours elapsed, so an unchanged habit no longer reads as "down 10%" every morning.
- Fixed: today's screen time (and app limits) reset at midnight instead of up to a minute later; "1,000 usd in eur" converts a thousand, not one.
- Fixed: hidden apps from very old backups stay hidden after import; lock-service and grayscale device state is cleared after an Android backup restore or device transfer.
- Gesture letters match resampled shapes, tolerating drawing size, speed, modest slant and reversed strokes; ambiguous marks and straight swipes are rejected.
- App actions use consistent labelled sheets on home and in the app list; home keeps its replacement actions, removal offers Undo, and a locked layout offers Unlock. Renames stay local to home or the personal app list, and package-only controls no longer affect work-profile copies.
- Onboarding offers optional explanations for home, search, gestures, Calm tools, appearance and backup; setup states and spoken captions now explain what is enabled.

- Usage access is named as the permission it is: setting an app limit without it asks for it instead of saving a limit that never fires, the App limits row reads "Needs access" when it is missing, and the Focus and Grayscale rows say "Scheduled" / "Automatic" instead of "Off" while a schedule or trigger is armed

- Text follows the Android font size (up to 200%); the in-app text size is now
  a relative step on top of it (Smaller / Default / Large / Larger) instead of
  replacing the system setting

- Fixed: the home screen's date and battery % now refresh while it stays
  visible (midnight rollover, timezone change) instead of only on resume

- Screen-time graph is accessible: TalkBack reads each day as its own item,
  keyboard D-pad/Enter selects a day, and secondary text (graph labels, sheet
  captions, onboarding caption) is darkened to 60% for 4.5:1 contrast in the
  light theme
- Edge-to-edge done properly for Android 16: home, the app drawer, Settings,
  onboarding and every bottom sheet pad by the real status bar, navigation bar
  and display cutout instead of fixed guesses, the keyboard no longer covers
  drawer results, and Back outside home is delegated to Navigation for the
  upcoming predictive-back transitions
- Fixed: rotating the tablet or losing the app in the background while a
  widget's permission or setup screen is open no longer loses the widget;
  a widget the system invalidated (reboot, app update) is asked for again
  next time instead of vanishing, keeps its place and height, and leftover
  widget IDs are released
- New setting "Open single match automatically" (on by default) turns off the
  drawer's single-match auto-launch; it is also off while TalkBack or another
  screen reader is on, so Enter or a tap always launches

- Typing a number, a sum, a unit or currency conversion or a phone number in
  the drawer no longer auto-launches the one app that happens to match it
- Swipes and taps feel the same on every phone and tablet: swipe thresholds
  now scale with the device's touch settings, a shaky or long tap no longer
  turns into a swipe, pressed labels dim on touch and clear once a swipe
  starts, and haptics (long-press, letter recognised or rejected, locked
  layout) follow the system touch-feedback setting

- TalkBack, Switch Access and Voice Access users can leave home: the home
  screen and every app row offer All apps, Settings, Notifications, Add widget
  and the configured swipe apps as actions, an "All apps" row appears under
  the apps while TalkBack is on, and TalkBack no longer stops on the hidden
  lock helper (where a double tap locked the phone). Screen time, the
  settings info icon and the drawer's work-profile dot now have spoken labels

- Onboarding stays until you finish or skip it, instead of never coming back
  if Parem was closed or restarted partway through

- Pressing Home with a Settings sheet open closes the sheet instead of
  leaving it over the home screen, where using it could crash Parem; a fast
  double-tap on a Settings row that opens a list no longer crashes either

- Rotating the screen with Settings open no longer crashes Parem (which
  could make Android drop it as the home app)

- Release APKs no longer carry Google's encrypted dependency-info block, a
  step towards F-Droid

- Quiet notifications use less battery: notifications that are never hidden
  (ongoing, calls, media, allowed apps) skip the system lookups

- New first-run screens: Parem asks to become your home screen only when you
  tap "Set as home screen" (a second tap opens the system's home-app settings
  if the dialog doesn't come back), then offers optional Calm setup: screen
  time, slowing down an app, quiet notifications, double tap to lock and
  grayscale, each skippable. Shown once to updating users too. The feature tour
  is gone, and granting home no longer bounces you into Default apps settings
- Per-app grayscale: long-press an app and tap Grayscale to see it in
  grayscale. The screen turns grey while that app is in front, including after
  recents and notification switches, and color comes back on Home or in any
  other app. Needs the grayscale permission, usage access and Parem as default
  home; the menu walks through each one
- Tablets, foldables and wide windows: Parem rotates freely from 600dp up
  (phones stay portrait), the portrait lock is released when a foldable
  unfolds, and settings and the app drawer keep a readable width instead of
  stretching edge to edge
- Lock without accessibility: when Android turns Parem's accessibility service
  off (e.g. Advanced Protection), the lock gesture can fall back to device
  admin. Opt-in from the lock explanation or Settings › Gestures; the tradeoff
  is stated first: every unlock after such a lock needs your PIN, not your
  fingerprint. Turn it off from the same Gestures row
- Quick actions in search: type "alarm 7:30", "timer 10m", "event friday 3pm
  dentist" or "remind me 5pm call mum" (Estonian too: "äratus", "taimer",
  "kohtumine", "tuleta meelde") and press Enter or tap the line to set it in your
  clock app or open your calendar prefilled. No new permission. While you type
  one, an app whose name starts the same way doesn't auto-launch; the empty
  search field now shows a different example of what it can do each time
- App shortcuts in search: with Parem as the default home app, typing a
  shortcut's name (e.g. "liked" for Spotify's Liked Songs, "incog" for Chrome's
  New Incognito tab) lists it under the app results; tap or Enter opens it,
  through the same limits, pause and focus rules as the app
- Settings search: type a setting's name in the drawer (e.g. "keyboard") and
  tap the "Settings ›" line to open Settings at that row; Enter opens it too
  when no app matches
- Search history (Settings > Home Screen, off by default): when on, the empty
  drawer lists your last five drawer launches and searches; tap one to open it
  again. It stays on this phone (not in the settings export or cloud backup),
  Clear wipes it, and turning it off deletes it
- Crash reports (Settings, off by default): when on, a crash is saved on the
  phone and offered on the next start; you send it yourself through an app you
  pick, or discard it. Nothing is collected or sent automatically
- Parem now needs Android 10 or newer (was Android 7.0)
- Grayscale (Settings > Digital Wellbeing): turn the screen grey now, during
  focus, or after opening an app past its limit until you come back to Parem.
  Needs a one-time permission: on Android 11+ Parem pairs with Wireless
  debugging on the phone itself (type the code into its notification); with a
  computer, a WebUSB page or one adb command does it. Parem restores your own
  color-correction setting exactly and backs off if you change it yourself
- Hide from shade, keep for later (off by default): pick the apps
  allowed to alert; notifications from every other app leave the shade and wait
  in a quiet list you open with a swipe gesture. Calls, alarms, media,
  navigation and emergency alerts are never hidden, and hidden items come back
  on their own within 8 hours. Needs notification access; no notification
  content is stored or sent anywhere
- Private space (Android 15+): with Parem as the default home app, private
  space apps appear in their own section at the bottom of the drawer, with a
  header to lock and unlock the space. Locked apps are not shown or searchable,
  and private apps cannot be put on home slots, swipes, gestures or folders
- Website shortcuts: long-press a home slot (or use "Add website…" when creating
  a folder) to put a website there; it opens in your browser, or in an
  installed web app that claims the address, and survives settings export/import
- Scheduled focus: the Focus mode sheet can now turn focus on by itself in
  weekly windows (for example work 09:00–17:00 Mon–Fri, sleep 22:00–07:00),
  with the same allowed apps. Disable pauses it until the current window ends;
  a blocked app's message says when the schedule ends and where to pause it
- When Android turns off Parem's lock service after it has worked (an update,
  a crash or a security setting), the lock gesture now explains that once
  instead of doing nothing; later taps show a short note until it is back on
- The screen-time sheet now compares this week with last week: daily average
  up or down against last week, and the app that rose and fell the most.
  Android keeps a limited usage history (often about ten days), so last week
  can be compared over only the days still on record (the sheet says how many)
- Mindful pause: for an app with a time limit, turn on "mindful pause" (home
  slot long-press or the App limits sheet) and every launch of it — home slot,
  folder, drawer, search, gesture letter, swipe app — first asks why you are
  opening it and waits 5 seconds; going back returns home. App limits now also
  apply on those routes, not just home slots and the drawer
- E-ink phones (Boox/Onyx, Hisense A-series, Mudita and other e-ink brands)
  are now recognised and get no screen transitions, drawer or sheet animations;
  light theme is only the first-run default there, so a dark-theme choice sticks.
  With any system animation scale at 0, bottom sheets also open without sliding
- Parem no longer asks to see every installed package (`QUERY_ALL_PACKAGES`);
  it declares only the app kinds it uses: launchable apps, launchers, icon
  packs and widget providers
- Target Android 16 (API 36).
- The widget picker lists work-profile widgets (under the badged app name) and,
  on Android 15+, shows a live preview for widgets that publish one
- Lock screen gestures (double tap, swipe) now show a clear disclosure of what
  the accessibility service sees and ask for consent before opening
  Accessibility settings, from Settings and from the home screen; declining
  leaves the lock off, and the service no longer reads screen content
- Fixed: with system animations turned off, the app drawer (and other
  screens) could stay stuck on screen instead of closing (from Olauncher #713)
- Fixed: phones with adaptive refresh rate (LTPO) screens could be mistaken
  for e-ink displays when idle, forcing the light theme and turning off the
  drawer animation (from Olauncher #724)
- New "Bold font" toggle under Appearance swaps the light typeface for a
  heavier one on home, drawer and settings text (from Olauncher)
- The drawer search converts currencies ("10 eur in usd") using the European
  Central Bank's daily reference rates, showing the rates' date. Typing a
  currency conversion may make one anonymous download a day of the public
  rates from www.ecb.europa.eu; nothing you type leaves the phone
- New "Lock home layout" toggle under Home Screen: while on, long-pressing a
  home app or folder no longer opens the change/folder/limit/delete menu, so
  the layout can't be edited by accident (from Olauncher #726)
- Keyboard and D-pad: home apps, clock and drawer rows can be reached with the
  arrow keys and opened with Enter (long-press Enter for the menu); typing a
  letter or digit on the home screen opens the drawer search with it, and the
  Menu key opens the drawer (from Olauncher)

## v5.7.0

- The number-of-apps picker now knows how much room the home screen actually
  has: counts that don't fit next to your widgets are dimmed and rejected
  with a hint, instead of apps silently disappearing behind a widget
- Landscape widgets now start straight below the clock (cleared dynamically
  from the clock's real height) instead of centering beside the app list
- Fixed: tall bottom sheets (screen time, app limits, folder creation) now
  scroll and open fully expanded on landscape/short screens instead of
  clipping or peeking half-hidden
- Fixed: gesture letters now work in tablet landscape — the landscape home
  layout never had the drawing overlay (PAREM-120)
- Removing an app limit now shows "No limit" immediately, matching the
  reopened dialog
- Fixed: imported app limits now apply immediately — a stale in-memory cache
  survived the post-import restart and kept enforcing the old limits
- Fixed: typing in the drawer could stutter with contact search enabled on
  large address books (contact match keys are now computed once at load)
- Fixed: a rare mis-sort or crash when the app list was loaded from two
  places at once (shared collator was not thread-safe)
- Fixed: the app-limits dialog no longer opens empty when tapped right
  after opening settings
- Fixed: importing exported settings did nothing — leaving the launcher for
  the file picker (or any settings-launched dialog) popped the settings
  screen behind it, so the picked file's result had nowhere to return to.
  Pressing home still resets to the home screen
- Omnibox: opt-in contact search. Turn on "Contact search" under Home Screen
  settings (grants Contacts access when you enable it) and the drawer surfaces
  a matching contact to call — apps still list first. Off by default; the
  toggle is the only thing that ever asks for the permission (PAREM-104)
- On tablets in landscape, widgets now sit in their own column to the right
  of the home apps instead of stacking above/below them; portrait and phone
  layouts are unchanged
- Removed the inherited 4-hour self-recreate + cache wipe (PAREM-108
  phase 3) — the launcher no longer restarts itself periodically; the
  theme-mismatch recreate stays
- Redesigned bottom sheets: rounded corners, drag handles, tap ripple, and
  one consistent style across the screen-time, focus-mode, app-limit,
  folder, and widget dialogs (checkboxes/radios now match the mono theme)
- The screen-time sheet now shows the week's most-used apps (icon, name,
  weekly total) under a cleaner 7-day graph that highlights today and
  keeps zero-usage days visible, plus a daily average; tapping a day's
  bar switches the list to that day's top apps (tap again for the week)
- The app list is now re-queried from the system only after a package
  change (install/uninstall/update/profile toggle) instead of on every
  drawer open, and returning to the home screen no longer runs per-slot
  installed-app system calls — PAREM-117, no user-visible change
- The folder-creation and focus-whitelist app pickers have a search field:
  typing filters the list live (same matching as the drawer omnibox),
  clearing it shows all apps again — PAREM-114
- App icons (drawer rows, home-screen slots) are now decoded once and
  reused instead of being re-decoded on every list bind and every return
  to home — PAREM-116, no user-visible change
- Today's usage-stats scans (home-screen total, drawer per-app times,
  app-limit checks) now share one short-lived cache instead of running
  three separate event-log scans — PAREM-115, no user-visible change
- The 7-day screen-time graph now caches completed days for the session
  and re-scans only today on open (PAREM-115, no user-visible change)
- Omnibox: unit conversion mode ("5 km in mi", "100 f to c") alongside the
  existing calculator, dial, and web search modes — length, mass,
  temperature, volume, speed, and data size
- The 4-hour self-recreate + cacheDir wipe is now gated behind a hidden pref
  (default ON, unchanged behavior) — phase 1 of PAREM-108, no user-visible
  change yet
- Fixed: a stale cached temperature after a failed weather fetch is no
  longer shown as if it were current — dimmed once it's 3-24h old, hidden
  once it's over 24h old (PAREM-106)

## v5.5.1

- Fixed: swipe up opens the drawer again while gesture letters are enabled
  (the overlay now only captures strokes that change direction — straight
  strokes stay swipes)
- Fixed: home screen re-fits its app rows after widgets load, so pinned
  apps no longer overflow behind widgets
- Fixed: onboarding now shows once per onboarding version — a fresh
  install restored via Android backup skipped it entirely
- Sort-by-usage falls back to the launcher's own open counts when the
  usage-access permission isn't granted

## v5.5.0

### New
- New app icon: a minimal `>_` prompt (with Android 13+ themed-icon support)
- Onboarding now introduces the omnibox
- App drawer shows daily open counts next to usage time ("1h 23m · 7×")

### Omnibox — the search bar is now the single point of truth
- Fuzzy app search: initials (`gm` → Google Maps) and word-prefix tokens
  (`s ki` → Shaurmas Kitchen), diacritics-insensitive
- Inline calculator: type `2+2` and see `= 4` live; tap or enter to copy
- Dial mode: type a phone number, enter opens the dialer
- Space-prefixed queries search Google on enter; `!bang` queries go to
  DuckDuckGo (fixed: previously pointed at the defunct duck.co)

### Removed
- Quick Notes: the note overlaid the last home slot, hiding the app under
  it and jumping slots during layout fitting — inherently janky, and a
  launcher doesn't need to be a notes app

### Fixed
- Widgets now work in landscape on tablets (the landscape layout was
  missing the widget containers entirely)
- Drawing a gesture letter no longer also triggers a swipe action, and
  strokes that start on an app label now track correctly
- Omnibox modes no longer hijack enter when the drawer is open as an
  app picker
- App info and uninstall now work for work-profile apps (from upstream
  Olauncher, #446)
- Auto-launch no longer fires mid-composition on CJK keyboards (from
  upstream, #629/#694)
- Focus Mode can no longer block the phone app, and opening it from
  Settings no longer shows an empty whitelist
- "Scheduled" theme mode now asks for light/dark times (previously silently
  used 07:00/19:00 with no way to change) and applies immediately
- Long-pressing clock/date no longer wipes the chosen app if you back out
- Deleting a Quick Note no longer deletes the app pinned under it
- Flashlight toggle stays in sync when quick settings switches the torch
- About/GitHub/Privacy settings rows no longer silently do nothing

### Performance & battery
- Bad-habit limit checks no longer re-scan the whole day's usage events on
  every app launch (60s cache)
- Icon-pack lookups no longer walk the pack's resource table on every
  drawer scroll (resolved-ID cache)
- Removed a LayoutTransition on the activity root that animated every
  screen change

### Internal
- HomeFragment split (widget system extracted to HomeWidgetController),
  shared BottomSheetMenu builder replaces ~12 hand-built dialogs, ~900
  lines of dead code removed
- First unit test suite (37 JVM tests); debug-build CI workflow with APK
  artifacts; ARCHITECTURE.md maintainer docs

## v5.4.0

- Settings restructure, feature simplification, Olauncher rebrand to
  Parem Launcher (see git history)
