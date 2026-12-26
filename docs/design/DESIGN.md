# Parem design rules

These rules follow the Rust launcher. Source paths below start in
[`rust-launcher/src/`](../../rust-launcher/src/).
The earlier proposal is at `archive/docs-2026-12-09:docs/design/DESIGN.md`.

## Menus

- Give each menu one to three actions. Apps, fonts, widget providers,
  saved rules and other user content stay in lists. Pick a value with
  one control and commit explicitly. Back discards an unfinished choice.
- Settings has two levels: the root lists topics, each with a hint naming
  what is inside, and every setting is at most two taps from the root. The
  one-to-three rule covers menus, not Settings. `settings/navigation.rs`
  defines both levels. Back returns to its parent, or to the original query after a search jump.
  Every setting needs a route. Searching for a switch never changes it.
- Edit shortcuts on Home and manage installed apps in the drawer.
  Keep destructive actions explicit. Removing a shortcut offers Undo.
  Removing a widget asks first because Android releases the ID.

## Text scale

- Use sp for text. `ui/style.rs` applies Parem’s step on top of Android’s
  font scale. The choices are 0.85, 1.0, 1.15 and 1.30. The shared
  `home_rules::effective_scale` keeps the effective scale at least 0.85
  and caps increases at 2.0 while honouring a higher system setting.
- A fresh install starts at Large. Existing choices survive an upgrade.
  `prefs.rs` checks the original settings before writing defaults.
- Home measures the rendered rows, including wrapped names, to fit the
  available height. The number of held notifications never takes part in
  that fit: `Space::held_below` gives it a line under the header only where
  shortcuts and widgets leave the room, and keeps that line while nothing
  is held. Otherwise it stands beside the date. Keep a single page. If
  shortcuts no longer fit, `home.rs` shows their names in the overflow
  notice.

## Type roles

- The clock is the display. `home/clock.rs` uses 64sp on phones, 88sp on
  tablets and 42sp in a short window. The date and screen-time total
  have lower emphasis.
- App names, settings section headings and sheet titles use 28sp or
  32sp. Settings and sheet body text use 18sp or 20sp. Use 14sp for
  captions. See `settings/table.rs` and `sheet.rs`.
- Use `Ui::text` for body text and `Ui::title` for display text.
  `ui/style.rs` applies the chosen face. Light keeps a regular body face.
  A custom file from `documents/font.rs` supplies both. Preserve the face
  when making a settings value bold.

## Space and qualifiers

- Use dp for spacing and hit targets. `ui/style.rs` requests portrait
  below 600dp smallest width. Recheck that boundary on configuration
  changes, including folding and unfolding.
- Home has no separate tablet keyline. In landscape, widgets use their own
  column next to the app list. Otherwise the chosen placement puts them
  above or below the apps. Widget space is a separate destination. Its
  name is spoken only. An empty page shows Add widget and Move from Home
  at the bottom, sized to their text; a swipe that starts on them moves
  the page. Once the page holds a widget, Add widget stays under the last
  one and Move from Home moves into the page menu:
  a hold on the background, which always ends in a 96dp strip so a full
  page still has room to hold. The menu always offers
  Settings; screen readers reach it through the page's long-press action.
  A hold on a widget opens only that widget's options. At six widgets, Home
  included, a line that names the limit replaces Add. Two or more widgets
  use two equal columns when the window is at least 840dp wide. A 48dp strip
  below each provider keeps its controls separate from the widget's bar.
  Horizontal swipes on the background move the page with the finger. Motion
  stays off on e-ink and with system animations disabled. Home stays still
  while drawing letters so the trail tracks the finger.
- `drawer/views.rs` and `settings/table.rs` calculate side padding from
  available width and height. Onboarding centres its content at about
  560dp maximum width with at least 32dp on each side.

## Colour

- `ui/style.rs` sets foreground, secondary text, accent, surface and
  scrim colours. `sheet.rs` adds outlines, destructive actions and the
  text colour for filled buttons. System-bar icons follow the theme.
- Home puts shadowed text over the wallpaper. Its text, shadow, dim layer
  and system-bar icons take the colour that reads well on the picture as it
  is. Android's hint or the main colour decides (`hint_tone` and
  `luminance_tone` in `core/home.rs`). Without an answer, a pale picture gets
  dark text (`pale`) and the theme decides on the rest.
- Dim wallpaper is Automatic until the user picks On or Off. Automatic gives
  the daily photo a 40% layer. Another picture gets one only when Home is hard
  to read without it (`wallpaper_look`): 50% black under light text or 40%
  white under dark text. On is always 40%. The layer reaches behind the
  system bars, never over their icons.
- The drawer, Widget space and settings use a 90% surface over the
  wallpaper. Sheets use a solid surface.
- On e-ink use opaque black and white, without wallpaper dim or text
  shadows. Light is the default until the user chooses a theme.
  Settings and sheet rows use an outline for press and focus feedback.

## Sheets

- Build menus with `Ui::sheet`. Use `Ui::child_sheet` when Back should
  reveal the parent. `sheet.rs` owns the bottom-aligned window, drag
  handle, navigation and keyboard insets and 640dp maximum width.
- Use `Row` for actions and choices. Summaries belong to the same spoken
  row. Pickers mark the current choice. Use `section` and `gap` to group
  rows.
- Put the calm choice first at full emphasis and dim the choice that
  increases use, such as “Open anyway”. Give destructive actions an
  exact label and put them last after a gap.
- Give a long list its own sheet with one scroller. The app checklist
  in `sheet/checklist.rs` is a working example.
- Keep the rounded surface on the scroll view. Its padding keeps the rows
  clear of the top corners and navigation buttons as they move. Show a
  steady 2dp scrollbar when the sheet has more content than fits.
- When a scroll reaches the top and becomes a pull on the sheet, send
  the scroll view a cancellation. Otherwise Android can leave the list
  stretched after the finger lifts. Keep the original touch event intact.

## Motion

- Check `Ui::still` before adding motion. It is true on e-ink or when
  Android's window, transition or animator scale is zero.
- Show the full menu on the first frame. The sheet rises 2% of the
  window height as a unit. The time picker grows from 98% of its final
  size. Both start at 90% opacity, settle in 80 ms and exit in 70 ms at
  normal speed. Keep these transitions in `rust-launcher/res/anim/`.
- Use `Ui::fade_to` or `Ui::settle_y` in `ui/motion.rs` for short feedback.
  Android applies the animator scale. Use `Ui::feedback_duration` for
  cleanup that has to run on the same timeline. Keep taps available
  throughout the transition.

## Haptics

- Use `View.performHapticFeedback` without flags so the system setting
  applies. Never call `Vibrator`.
- Keep haptics for deliberate feedback such as a long press, recognition
  or rejection of a letter, and crossing the drawer pull-to-close
  threshold. Check `home/input.rs`, `widgets/touch.rs` and `drawer/input.rs`.
  Keep ordinary taps and launches quiet.

## Gestures

- Read touch slop, double-tap slop and minimum fling velocity from
  `ViewConfiguration`. `home/input.rs` routes a single touch stream.
  Once a letter is captured, the same stroke cannot also launch a slot
  or swipe to the drawer.
- A page with widgets has two states (`widgets/edit.rs`). Normally a tap or
  hold on a widget's bar opens its options, and a drag that starts there
  belongs to the page. Resize widgets, in the options and in the page menu,
  starts edit mode: the bars turn thicker and take the accent colour, a drag
  resizes and in Widget space a hold reorders. Back, Home, a tap on a widget
  or the background, a sheet, another page or a stop ends it. Never save the
  state. With Lock home layout on, Home widgets offer only Unlock, and so
  does adding one there or moving one in.
- `home/accessibility.rs` offers named actions for All apps, Settings,
  Notifications, Add widget, Open widget space and what the left and right
  swipes do on the background and each slot. Holding the background opens Widgets, Focus
  and Settings. Wallpaper lives in Appearance and grayscale in Calm.
- Keep single-match auto-launch off during touch exploration or spoken
  feedback. `drawer/input.rs` checks again before a pending launch.

## Accessibility

- Give tappable rows at least 48dp height. Mark settings sections and
  sheet titles as accessibility headings.
- Present the settings label and value as one spoken row. Switches also
  expose their checked state. Keep separate actions such as the daily
  wallpaper source and Clear history reachable.
- Sheet actions use Android Button, CheckBox and RadioButton roles.
  Keep decorative handles out of traversal. The invisible lock view
  needs a delegate to retain click events. See [trap 1](../../ARCHITECTURE.md#traps-a-new-maintainer-should-know).

## Copy

- Use string resources. Follow [the language and fallback rules](../../AGENTS.md#code-rules).
- Use sentence case. Avoid exclamation marks. Use “…” for an action
  that asks for more input. Separate settings path components with “ › ”.
- Use localised durations for screen time. Timer hints use the shared
  `action::duration_text` units. Wrap app names with
  `BidiFormatter.unicodeWrap` when inserting them into sentences.
- The settings section is “Calm”. “Digital Wellbeing” is a search alias.
