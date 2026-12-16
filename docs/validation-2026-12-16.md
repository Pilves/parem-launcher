# Launcher validation on 16 December 2026

[Widget space](https://github.com/Pilves/parem-launcher/pull/146) was tested
on top of the [v7 fixes](https://github.com/Pilves/parem-launcher/pull/147).
The tests used disposable x86-64 emulators on a shared host. All widget
interaction tests used the Play preview. The release comparison used separate
builds with no widgets on Home.

## What to check before release

1. **Repeat the first widget picker open on hardware.** On Android 15 the first
   open before Parem was the default Home hit a 5,002 ms input timeout. The
   trace showed the render thread waiting for a buffer while the main thread
   dismissed a dialog. No later launcher timeout occurred in that session.
   The cause is unresolved.
2. **Check contrast and large text.** On a 320 × 640 dp display with Android
   font scale 2.0 and Parem text scale 1.15, the 48 dp default-Home prompt
   clipped its second line. Try a minimum height and wrapping in
   `home/clock.rs`, then check the remaining room for shortcuts. Light and
   dark text both lost contrast over parts of the stock wallpaper. The drawer
   left one row above the keyboard at this scale. Widget picker app names
   lacked accessibility heading semantics.
3. **Keep the six-widget limit for now.** Test larger, frequently updating
   providers on a lower-memory phone before revisiting it. The short run
   below cannot establish leak freedom or the cost of a seventh widget.
4. **Finish the [device checklist](RELEASE_CHECKLIST.md).** In particular,
   listen with TalkBack, test a work profile while locked, try an OEM Android
   15 widget picker, and check ghosting and feedback on a physical e-ink panel.

## Android 14 and the v7 fixes

The emulator reported one 10 Hz display mode after setting
`hw.lcd.vsync=10` in the AVD. With no saved theme, Parem wrote
`APP_THEME=1` and displayed black controls on white. The AOSP analog clock
drew white on transparent and disappeared against that page. In the final
build (`63e2bcb2`), choosing **Widget background → Dark** made the dial
visible. Moving to Home and restarting retained Android ID 3 and the dark
background. The default stays transparent. A swap resets the background.

With `10ab4abc` as default Home, the Daily new wallpaper switch showed
the sites and IP address disclosure. Cancel left the switch off. Licences
showed the Parem and Olauncher credits and Rust dependency notices. Back
exited the shortcut app picker with “ca” in search. In the drawer the first
Back hid the keyboard and the next returned Home with the query still
populated before exit. These checks used an offline emulator.

An independent smoke test timed out waiting for setup on a fresh API 34
emulator. Android logged an input timeout for Quickstep (`com.android.launcher3`)
before starting Parem. Selecting Wait brought that error back. After closing
Quickstep, the unchanged Play and Full smoke tests passed with display
resizing. Two CI runs showed an Android app error dialog, but neither log
identified the package. This is separate from the API 35 picker timeout.

The Play debug upgrade check used copies of the v6.3.1 and current APKs
signed with the same temporary test key. The app retained its UID, Home
slot and theme schedule. The old WorkManager job was retired. This check
did not migrate a configured widget from Kotlin.

## Android 15 widget lifecycle

On AOSP API 35 (build 12368160), a synthetic provider published a home-screen
preview with no static preview. At `1b70fe0f`, becoming the default Home and
accepting one bind still produced only a label. Selecting **Always allow** in
Android’s bind dialog made the generated preview visible. This observation
may help reproduce the device report. It does not establish that every
provider or device has the same cause.

- Cancel at binding and again at provider setup. Each cancellation removed the
  reserved ID from the host and cleared the pending state.
- Kill Parem during setup for ID 5. The fixture returned success with ID 104.
  Parem restarted in Widget space, bound only ID 5 and cleared the pending
  record. This exercises the result handling from PR #147.
- In the intermediate build (APK SHA-256 prefix `6effcb16`), hold the first
  handle for 800 ms and drag onto the second provider. Both ID lists changed
  from 5,6 to 6,5. ID 5 retained its 306 dp height.
- Add two analog and two digital clocks to the two test providers. All six
  survived updating to `10ab4abc`. A seventh add showed the limit message.
  With persistent binding access revoked, Swap widget showed the two fixture
  icons and the static Calendar and Clock previews.
- With all three animation scales at 1, swipe right to open, then swipe left
  on the background to return. Tapping the analog clock opened Clock and
  Back restored the widget scroll position.

After one warm-up, six 200 ms swipes on `10ab4abc` each showed 3–5 app
frames completed before release. Median time from release to completion of
the first frame **starting** after release was 216 ms (range 120–287 ms).
This excludes frames in progress on release, which completed 4–102 ms later.
Neither measure times the last provider becoming usable. Median on-page
proportional set size (PSS) over three snapshots was 50,892 KiB after open
two and 50,960 KiB after open six, with 63 views and one activity both times.

## Android 16 layout and input

On a Google APIs API 36 image with 16 KiB pages, the two onboarding steps
wrapped and scrolled on a 320 × 640 dp display. Home exposed Open widget
space as an accessibility action. Two Google Clock faces survived upgrades
from `1b70fe0f` through the intermediate build to `10ab4abc`.

At 1280 × 800 dp the intermediate build placed the two clocks side by side
in 608 dp hosts, each with a separate, numbered 48 dp control. The menu
changed the first height from 200 to 280 dp. Narrowing the display restored
one column. Scrolling over the second clock left both heights intact. Dragging
the first handle set 204 dp and the menu showed that value after restart.

At 200% system font size, Parem scale 1.15 and animator duration scale zero,
`10ab4abc` kept the move commands and hid the drag hint. Tab focused the
clock provider. Directional Down reached the handle, then Enter, Down and
Enter opened Widget height. Three Down presses and Enter set 160 dp,
confirmed in the saved preferences. The settings rows and widget sheets
wrapped. This checked focus and the accessibility tree without spoken output.

## Kotlin and Rust on Android 14

Rust had lower median cold start and PSS on this emulator. Typical drawer
and typing times were close, but the slowest Rust samples were longer.
Profile opening the drawer, typing the first character and clearing the last
character on idle hardware before changing search or list code.

We used the [comparison harness](../rust-launcher/tests/performance.md)
on AOSP API 34 build 11228894, Pixel 6 profile, SwiftShader, 1080 × 2400
at 420 dpi, two virtual cores and 2304 MiB RAM. Both were fresh Play release
installs compiled with ART `speed`, an empty Home slot, no widgets, the
documented five preference values, visible software keyboard and animations
off. Kotlin v6.3.1 used R8 at `3d73308b` (APK SHA-256 prefix
`0d007387f64a`). Rust used `1b70fe0f` (`4329227235f3`), before the
final widget refinements. Builds and other emulators shared the host.

The order was ABBA then BAAB, where A is Kotlin and B is Rust. In the last
block Android reported a frame completing 7.27 seconds before its input
started. The harness rejected this sample and restored Home. We repeated
the **entire final AB pair** with a temporary copy that changed only the
loop order and import path. The table uses the first six blocks plus that
repeat. Both runs restored the original Home.

| Measure | Samples per app | Kotlin median | Rust median | Kotlin mean | Rust mean | Kotlin p95 | Rust p95 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Cold start (ms) | 20 | 904.5 | 742.5 | 954.2 | 788.6 | 1264 | 1105 |
| Return from Settings (ms) | 60 | 119.5 | 113 | 149.1 | 148 | 309 | 376 |
| Drawer next frame (ms) | 20 | 34.5 | 33.9 | 46.4 | 64.8 | 72.1 | 156.6 |
| Typing and deletion (ms) | 64 | 26.5 | 26.1 | 26.9 | 31.4 | 41.2 | 77.7 |
| Home PSS (KiB) | 4 | 34,743 | 24,709.5 | 34,590.8 | 24,689.3 | 34,936 | 25,232 |
| Drawer PSS (KiB) | 4 | 39,101.5 | 26,057 | 38,749.8 | 26,084 | 39,608 | 26,666 |

The drawer measure uses the next completed app frame after release.
One of 20 swipes lacked an input tag in **each** app. Unrelated redraws
can contribute. The key measure uses the first input-associated frame
for each letter and deletion. Counting all completed frames in the typing
windows, including untagged redraws, 16 of 141 Kotlin frames and 0 of 111
Rust frames took over 100 ms. Neither proxy measures when results were
fully visible. PSS apportions shared pages. Each PSS sample is the median
of three readings after discarding the first read.

The original last pair had the reverse cold-start result, 717 ms for
Kotlin and 856 ms for Rust. Including those original captures instead of
the repeat gives pooled medians of 860 and 770.5 ms respectively. Home
PSS medians stay close to the table at 34,660 and 24,666 KiB. These
numbers describe one shared emulator setup. Battery use, physical-device
responsiveness and a universal speedup cannot be inferred.
