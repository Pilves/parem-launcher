# Parem design rules

These rules describe the app as shipped. The 6.0 proposal this file replaces is `docs/design/DESIGN.md` under the tag `archive/docs-2026-12-09`.

## Text scale

- Parem's text size is a step on top of the system font size. It never replaces it. `MainActivity.attachBaseContext` sets `fontScale` to `TextScale.effective(system, step)`.
- The steps and the clamp live in `helper/TextScale.kt`. Only the Smaller step goes below the system value, and never below 0.85. Parem's step never pushes the product past 2.0.
- Home slot fitting measures rendered rows, so capacity follows the scale. Apps that no longer fit are announced in a Snackbar (`HomeSlotsController.announceHidden`).
- Text sizes are in `sp`.

## Type roles

The `TextAppearance.Parem.*` styles are in `res/values/styles.xml`. Sizes come from `dimens.xml` and `values-sw600dp/dimens.xml`. Sizes depend on screen width, never on density.

- Display: the clock. Subtitle: date and the screen-time total. Title: home and drawer apps, settings section headings, sheet titles. Body: settings rows and messages. Label: a sheet's primary action. Caption: summaries, usage time and hints.
- Sheets use `SheetBody`, `SheetLabel` and `SheetCaption`. These carry `?attr/mainFontFamily`, so the Font setting reaches sheet rows.
- Apply a role with `TextViewCompat.setTextAppearance`. Exceptions that still set `textSize` directly: in Kotlin, `ScreenTimeLimitDialog`, `ScreenTimeGraphDialog`, `HomeWidgetController`, `WeatherSettingsDialog.kt`, `GestureLetterConfigDialog` and `BadHabitDialogs`; in layouts, `dialog_weather_settings.xml`, `fragment_onboarding.xml` and `item_onboarding_row.xml`. The screen-time graph paints 10sp and 12sp labels.
- Bold marks the current value of a settings row (`TextSmallBold`).
- The Font setting is a theme overlay (`helper/FontChoice.kt`), or the user's own file (`helper/CustomFont.kt`). ARCHITECTURE.md explains how dialogs follow it.

## Space and qualifiers

- Padding, touch-target, sheet-width and corner tokens are in `res/values/dimens.xml`. Two corner radii exist: `corner_surface` and `corner_control`.
- Home layouts and `BottomSheetMenu` hard-code their dp values. There is no keyline or spacing-scale token: the unused `home_keyline`, `row_padding_vertical` and `space_*` dimens were removed on 2026-12-09, so nothing shifts the Home keyline on a tablet.
- Android ranks smallest width (`sw`) above available width (`w`). A dimen in both `values-sw600dp/` and `values-w840dp/` would always resolve from `values-sw600dp/` on a tablet, and a large phone in landscape would pick up the `w840dp` value. Landscape-tablet overrides therefore live in `values-sw600dp-w840dp/`, and there is no `values-w840dp/`.
- `content_side_padding` caps the reading width of settings, the drawer and onboarding. It is set per width in `values-land`, `values-w600dp` and the `values-sw600dp-w*` folders.
- Portrait is locked below sw600dp only (`@bool/lock_portrait`).

## Colour

Colours are in `res/values/colors.xml`. The theme is `AppTheme` (DayNight) in `values/styles.xml`; its parent `Base.AppTheme` holds everything that is not a colour. `values-night/styles.xml` overrides colour items only.

- Home text sits directly on the wallpaper. It uses `primaryColor` (pure black or white) and its alpha variants, and the `TextOnWallpaper` style adds a shadow. The optional wallpaper dim (`wallpaperDimColor`, `bg_wallpaper_dim`) defaults to on when daily wallpaper is on. It is never shown on e-ink.
- Everything else uses the tinted mono roles: `textColor`, `textSecondaryColor`, `surfaceColor` and `surfaceVariantColor`. The drawer and settings sit on `surfaceScrimColor`, a 90% surface over the wallpaper. Sheets use `bg_bottom_sheet` on `surfaceColor`.
- `accentColor` marks checked rows, a sheet's primary action, keyboard focus (`bg_focus_highlight`) and active controls. `destructiveColor` marks destructive sheet rows. Parem adds no other colour.
- Light and dark system-bar icons follow `@bool/light_system_bars`.
- On e-ink, `ThemeOverlay.Parem.Eink` makes every role opaque black or white, with no shadow. A light and a dark variant exist. Light is forced only while the user has not chosen a theme.

## Sheets

- Build every sheet with `ui/BottomSheetMenu`. Its `option(...)` parameters cover summaries, checked and single-choice rows, dimmed, destructive and primary-action rows. `sectionLabel` and `gap` group rows.
- `show()` opens the sheet expanded, with `skipCollapsed`, `maxWidth = sheet_max_width` and the navigation-bar inset. It also applies the user's font and turns window animations off when `skipAnimations()` is true.
- Pickers mark the current value as checked.
- The calm choice comes first at full colour. The choice that increases use ("Open anyway") comes second and is `dimmed`. A destructive action comes last, after `gap()`, with an exact label.
- One scroller per sheet. A long list opens in its own sheet.
- Every sheet is built on `BottomSheetMenu`; the weather sheet passes its search field and result list as a custom view. A sheet built any other way must follow the ARCHITECTURE.md rule for a direct `BottomSheetDialog`.

## Motion

- The single gate is `Context.skipAnimations()` (`helper/Extensions.kt`). It is true on e-ink, or when any of Android's three animation scales (window, transition, animator) is 0. Every animation checks it and jumps to the end state.
- Durations are in `res/values/integers.xml`. Navigation fades are in `res/animator/`, and sheet and popup window animations are in `res/anim/`.
- `ui/Motion.kt` owns press feedback (a draw-only 0.97 scale that never moves touch bounds), the row stagger and the window-animation watcher. Window animations ignore the animator scale, so `Motion.watchWindow` re-reads it while a dialog is open.

## Haptics

- Use `helper/Haptics.kt`: `View.performHapticFeedback` without flags, so the system touch-feedback setting holds. Never call `Vibrator`. The drawer's pull-to-close tick calls `performHapticFeedback` itself (`AppDrawerFragment`).
- A long-press that opens a menu, a recognised or rejected gesture letter, a refused locked layout and the drawer pull-to-close threshold vibrate. Taps, toggles, sheet rows and launches do not.

## Gestures

- Swipe thresholds come from `ViewConfiguration` through `helper/SwipeThresholds.kt`, never from raw pixels. A touch that never left the slop is a tap.
- All apps, Settings, Notifications, Add widget and the two swipe apps have a second route: custom accessibility actions on the home root and on each slot (`helper/HomeAccessibilityActions.kt`). The home long-press sheet also offers All apps, Notifications, Add widget, Wallpaper, a Focus session and grayscale. The double-tap action, gesture letters and swipe actions that are not an app have no second route.
- Single-match auto-launch is a setting. It is off while touch exploration or spoken feedback is on.

## Accessibility

- Tappable rows are at least `touch_target_min` tall.
- Settings section titles and sheet titles are accessibility headings.
- A settings row is one spoken node: label plus state (`ui/settings/SettingsRowAccessibility.kt`). Rows that open a picker announce their value but no role.
- Sheet rows announce as Button, CheckBox or RadioButton.
- Sheet handles and check icons are `importantForAccessibility="no"`. The invisible `@id/lock` view is hidden from TalkBack with a delegate instead: see Trap 1 in ARCHITECTURE.md.
- Settings rows keep `selectableItemBackground` on e-ink. Sheet rows use `bg_eink_control`.

## Copy

- Every user-facing string is a resource in `values/strings.xml`.
- Sentence case. No exclamation marks.
- Use "…" for an action that opens more input.
- Settings paths are built with `Context.settingsPath(section)`, which uses " › ".
- Durations use `Context.formattedTimeSpent` (MeasureFormat, narrow). The exception is `QuickActionParser.durationText`, whose units are English literals.
- App names inside format strings are wrapped with `BidiFormatter.unicodeWrap`.
- The settings section is "Calm". "Digital Wellbeing" survives only as a search alias.
