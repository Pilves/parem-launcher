# Compare the two launchers on a disposable emulator

Use an unlocked, English, single-user Android emulator with synthetic data. The harness requires an explicit emulator serial and the disposable-emulator acknowledgement. It refuses physical devices and unknown Home apps.

## Prepare the fixtures

Install and seed these two non-debuggable release builds before running the test.

| Build | Application ID | Activity |
| --- | --- | --- |
| Kotlin reference | `com.parem.launcher.perfref` | `com.parem.launcher.MainActivity` |
| Rust candidate | `com.parem.launcher.rust` | `com.parem.launcher.MainActivity` |

Use matching editions, ABI, compilation mode and install history. The harness checks the installed package flags and uses the notification permission declaration to distinguish Full from Play. It records both APK hashes. To compare fully compiled builds, have both fixtures compiled in Android's `speed` mode beforehand.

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

These timing proxies cannot establish screen presentation, search completion, CPU time or battery consumption. PSS apportions shared pages. Record the device image, renderer, APK revisions and configuration alongside the report. The repository's debug performance gate uses a different input sequence and workload. Keep its thresholds separate from these release comparisons.
