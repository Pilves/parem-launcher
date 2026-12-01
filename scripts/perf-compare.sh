#!/usr/bin/env bash
# Disposable CI emulator only. Run after functional tests, once Android is warm.
# The reference (smoke.yml builds it as ../perf-reference.apk) installs as
# .perfref beside the candidate, so both are measured in one interleaved run.
set -euo pipefail
mkdir -p app/build/perf/reference
for pkg in com.parem.launcher.perfref com.parem.launcher.debug; do
  if adb shell pm path "$pkg" | grep -q '^package:'; then
    adb uninstall "$pkg"
  fi
done
adb install ../perf-reference.apk
adb install app/build/outputs/apk/full/debug/app-full-debug.apk
PERF_REFERENCE_COMMIT=$(git -C ../perf-reference rev-parse HEAD) node --input-type=module <<'JS'
import {gate, measurePair} from './scripts/perf-budget.mjs';
import {writeFileSync} from 'node:fs';
const {reference, candidate} = measurePair('com.parem.launcher.perfref', 'com.parem.launcher.debug', 'app/build/perf/reference', 'app/build/perf');
reference.source = `${process.env.PERF_REFERENCE_COMMIT}; same runner, emulator and workload as candidate, interleaved`;
writeFileSync('app/build/perf/reference/result.json', JSON.stringify(reference, null, 2));
writeFileSync('app/build/perf/result.json', JSON.stringify(candidate, null, 2) + '\n');
process.exitCode = gate(reference, candidate);
JS
