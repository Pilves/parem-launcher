# Compare the two launchers on a disposable emulator

Use an unlocked, English, single-user Android emulator with synthetic data. The harness requires an explicit emulator serial and the disposable-emulator acknowledgement. It refuses physical devices and unknown Home apps.

## Prepare the fixtures

Install and seed these two non-debuggable release builds before running the test.

| Build | Application ID | Activity |
| --- | --- | --- |
| Kotlin reference | `com.parem.launcher.perfref` | `com.parem.launcher.MainActivity` |
| Rust candidate | `com.parem.launcher.rust` | `com.parem.launcher.MainActivity` |

Build the Kotlin reference from the `release/6.3` branch. Use matching editions, ABI, compilation mode and install history. The harness checks the installed package flags and uses the notification permission declaration to distinguish Full from Play. It records both APK hashes. To compare fully compiled builds, have both fixtures compiled in Android's `speed` mode beforehand.

Complete onboarding in both apps. Keep one empty Home slot visible, disable automatic launch of a single match, and use identical display, icon, keyboard and search preferences. For a seeded run set `FIRST_OPEN=false`, `ONBOARDING_VERSION_SEEN=3`, `AUTO_LAUNCH_SINGLE_MATCH=false`, `TEXT_SIZE_SCALE=1.0` and `SEARCH_HINT_OPENS=20`. The last value keeps hints stable across repeated openings. The harness cannot read private preferences in release builds. Check the prepared fixtures before collecting evidence.

Choose Launcher3 or one fixture as the original Home. The test temporarily selects each fixture as Home, force-stops the benchmark processes, reuses Android Settings with clear-top and single-top flags, sends swipes and types into the drawer. It leaves installations, application data, system settings and permissions in place. Normal use can advance counters inside each fixture. The harness restores and verifies the original Home in a cleanup block, including on ordinary failures and handled interrupts. If the host dies or ADB disconnects, check the original component in the first evidence record before continuing.

## Run

From `rust-launcher` with Node.js 22 or newer and ADB on the path, choose a new output directory under an existing parent.

```sh
node tests/performance.mjs --serial emulator-5554 --disposable-emulator --out /tmp/parem-comparison
```

Set `ADB` to an absolute executable path for a wrapper that forwards all arguments, including `-s`. Run the host-only tests with `node --test tests/performance.test.mjs`.

Use `--phase launch` for start and return times, `--phase interaction` for drawer, typing and memory, or the default `--phase all`. Add `--quick` for a transport and fixture check with one short block per side. Collect performance results without `--quick`.

## Sampling

The full order is ABBA then BAAB, with Kotlin as A and Rust as B. The harness starts both sides from stopped processes in every block, including consecutive blocks for one package. It excludes one warm-up per launch transition and one drawer warm-up in each block. It records UI hierarchies outside the timed windows.

| Measure | Samples per app | Interpretation |
| --- | ---: | --- |
| Cold | 20 | Android `am start -W` TotalTime after force-stop, explicit Home component and COLD state |
| Hot | 60 | TotalTime returning from Android Settings via implicit Home with HOT state |
| Drawer | 20 | Swipe release to next app frame completion, with tagged times also reported |
| Typing | 64 | Key down to first input-associated app frame completion for `settings` and eight deletes |
| Memory | 4 per screen | Home and drawer PSS in KiB, median of three reads following one discarded read per block |

The separate `set` probe exposes delayed redraws after the result list narrows. Typing, deletion and probe counts include frames that start less than 2.2 seconds after the last key. This fixed window excludes cursor blinks during a slow data collection command. A frame that starts within the window and finishes later still counts. The script waits 220 ms between injected keys in addition to command overhead. It checks the resulting text and focus after each capture. It records the keyboard setting and observed visibility. Check these for parity before interpreting differences.

## Read the evidence

`evidence.ndjson` preserves timestamped device responses, including transition outputs, field checks, filtered input events, frame data, memory samples and the restored Home. Treat it as private because UI dumps contain visible text. Successful runs also write `result.json` with per-block samples and pooled distributions. Report sample counts, median, mean and the slow tail together. The p95 uses nearest rank. Check both orders for drift and repeat on an idle host before drawing conclusions.

Frame intervals start at the device event timestamp. Only unflagged completed frames whose input handling starts before the next injected event qualify. A late completion remains eligible. Each key must have a frame with a nonzero input ID. Missing key frames, repeated selected IDs, unsupported windows and unexpected launch states fail the run.

Drawer transitions can redraw after Android drops the swipe's input ID. Both apps use the same next-frame proxy for every swipe, recorded as `swipeNextFrameMs`. This may include unrelated redraws. Every swipe must produce a frame and an open drawer. The report also counts untagged swipes and gives the first tagged time separately where available. Always show the missing count alongside the timing. Extra input-associated frames, incomplete rows and non-input redraws are recorded separately. `typingOver100ms` counts long frames from intended vsync to completion throughout the typing and delete windows. The tail counts include non-input frames after the final key of the probe or deletion.

These timing proxies cannot establish screen presentation, search completion, CPU time or battery consumption. PSS apportions shared pages. Record the device image, renderer, APK revisions and configuration alongside the report. `scripts/perf-budget.mjs` uses a different input sequence and workload. Keep its thresholds separate from these release comparisons.

## Measurements on 2026-12-15

### Startup on an Android 15 ARM64 tablet

On a physical tablet, Android reported a median cold launch of 175.5 ms
for Kotlin and 147 ms for Rust. On a return from Settings, the medians
were 58 and 59.5 ms respectively. The ranges overlap on returns.

| Transition | Build | Samples | Median | Mean | p95 | Range |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Cold | Kotlin | 12 | 175.5 | 179.6 | 203 | 163–203 |
| Cold | Rust | 12 | 147 | 147.1 | 156 | 138–156 |
| Return | Kotlin | 16 | 58 | 60.4 | 83 | 51–83 |
| Return | Rust | 16 | 59.5 | 60.1 | 70 | 51–70 |

These are Android `am start -W` TotalTime readings in milliseconds. One
initial open per package was excluded. Each of the eight blocks (ABBA then
BAAB) started from Android Settings. It included three force-stopped cold
starts and four returns via the explicit activity component. Android reported
COLD and HOT respectively for every included reading. Both packages used the
same five preferences listed above, one empty slot, no widgets and ART
`speed` compilation.

Temporary, locally signed builds kept the existing Home app in place. The
reference used the original R8-minified Kotlin Full release code (`9540f0b5`,
test APK `72d47c2a9092`). The Rust test APK (`eea59689ea34`) used the
Play library from `ff221a19`. Its ARM64 library, DEX and resources matched
the isolated build byte for byte. Both APKs omitted Home and app drawer
registration. The Kotlin build retained WorkManager components. The Rust
build requested no permissions. Neither test package ran as the default
launcher. Both were removed after verification.

This comparison covers an isolated start and return on a single tablet.
The different manifests and editions, small sample sizes and system
activity limit what can be inferred for a normal installation. The separate
emulator procedure uses two Full builds with the Home role.

### Where the Rust build spent CPU time

To choose what to optimize, I measured the calling thread's CPU time in
temporary instrumented Play builds. These were five cold-start sequences
per revision on the Android 14 x86-64 emulator with a clock, an empty slot
and no widgets. The table shows medians of the last four sequences in ms.
It compares two stages of the Rust port. The Kotlin comparison uses the
release procedure above.

| Function or operation | Earlier Rust `ba251ac9` | Rust `0a0ed7fb` |
| --- | ---: | ---: |
| Activity create | 81.84 | 26.75 |
| First resume | 19.33 | 6.01 |
| Widget start with no widgets | 0.97 | 0.01 |
| Resume from Android Settings | 1.96 | 1.98 |
| Home render after leaving the drawer | 29.98 | 19.80 |
| Drawer render | 32.79 | 20.98 |
| Drawer index lookup and construction | 6.88 | 0.41 |
| Initial launcher Settings render | 155.88 | 85.97 |

The clock now uses Android time notifications and localized text, and
the drawer loads its settings titles as an array. The widget host checks
for orphan IDs after layout on an empty cold start. On ordinary phone
layouts, Settings creates the visible rows first. Its offscreen rows finish
later. The widget and Settings measurements therefore include work moved
out of the initial call.

These samples helped identify expensive code paths. The emulator and host
load varied and some functions include others. Do not add rows together or
interpret them as screen presentation times. The profiler stayed in temporary
test builds. It is absent from both distributed variants.

### Idle time and repeated navigation

On the Android 14 x86-64 emulator I ran two 120-second idle intervals per
launcher, in ABBA order, with the Full debug builds compiled using ART
`speed`. Each was the default Home with clock and usage visible, weather
off and no widgets. Each interval crossed two minute boundaries. At 100
ticks per second, the Kotlin process used 6 and 6 CPU ticks. The Rust
process used 3 and 4. Neither changed its saved usage timestamp, totals
or preferences modification time. These samples are too short to estimate
battery life. Use the unplugged device test in the release checklist.

Separately, I opened the drawer, entered a short query and returned Home
100 times with the Rust Play debug APK at `ff221a19` on Android 14.
All 11 checkpoints had one activity, one view root and 19 views on Home.
Median Home PSS rose from 33,737 to 35,420 KiB and native heap PSS
from 15,656 to 16,776 KiB. Local Binder counts fluctuated from 26 up
to 237 and ended at 201. A heap dump after the run retained one launcher
activity, one clock receiver and no drawer input field. The short run
cannot rule out gradual growth. Check memory again during physical use.
