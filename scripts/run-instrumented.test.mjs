import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync, copyFileSync, chmodSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';

function run(state, stress = false, hangDiagnostic = false, playResult = 1, singleDevice = "true", inventoryResult = 0, perf = 'true', full) {
  const root = mkdtempSync(join(tmpdir(), 'parem-ci-'));
  try {
    mkdirSync(join(root, 'scripts'));
    mkdirSync(join(root, 'bin'));
    mkdirSync(join(root, 'scripts/test-inventory'));
    writeFileSync(join(root, 'scripts/test-inventory/discover.sh'), '#!/bin/sh\necho inventory-$1 >> phases\nexit "$TEST_INVENTORY_RESULT"\n');
    copyFileSync(resolve('scripts/run-instrumented.sh'), join(root, 'scripts/run-instrumented.sh'));
    copyFileSync(resolve('scripts/check-rust-emulator.sh'), join(root, 'scripts/check-rust-emulator.sh'));
    writeFileSync(join(root, 'gradlew'), '#!/bin/sh\necho "$*" >> phases\nif [ "$1" = connectedPlayDebugAndroidTest ]; then exit "$TEST_PLAY_RESULT"; fi\nexit 0\n');
    writeFileSync(join(root, 'bin/adb'), '#!/bin/sh\nif [ "$1" = get-state ]; then echo "$TEST_DEVICE_STATE"; fi\nif [ "$1 $2 $3" = "shell pm clear" ] && [ "$TEST_DEVICE_STATE" = offline ]; then exit 1; fi\nif [ "$TEST_HANG_DIAGNOSTIC" = yes ] && [ "$1 $2 $3" = "shell dumpsys dropbox" ] && [ ! -f hung ]; then touch hung; sleep 30; fi\n');
    writeFileSync(join(root, 'scripts/perf-compare.sh'), '#!/bin/sh\necho perf >> phases\n');
    writeFileSync(join(root, 'bin/timeout'), '#!/bin/sh\nprintf "%s\\n" "$*" >> timeouts\nexec /usr/bin/timeout "$@"\n');
    chmodSync(join(root, 'gradlew'), 0o755);
    chmodSync(join(root, 'bin/adb'), 0o755);
    chmodSync(join(root, 'bin/timeout'), 0o755);
    const result = spawnSync('bash', ['scripts/run-instrumented.sh', stress ? '2' : '0', perf, singleDevice, ...(full === undefined ? [] : [full])], {
      cwd: root, env: { ...process.env, PATH: `${join(root, 'bin')}:${process.env.PATH}`, TEST_DEVICE_STATE: state, TEST_HANG_DIAGNOSTIC: hangDiagnostic ? 'yes' : 'no', TEST_PLAY_RESULT: String(playResult), TEST_INVENTORY_RESULT: String(inventoryResult), PAREM_INCIDENT_MONITORED: '1' }, encoding: 'utf8', timeout: 15000,
    });
    const phases = existsSync(join(root, 'phases')) ? readFileSync(join(root, 'phases'), 'utf8') : '';
    return { result, phases, timeouts: readFileSync(join(root, 'timeouts'), 'utf8') };
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test('Play and Full have a 30 minute limit and ARM64 runs after the 22 minute performance phase', () => {
  const { result, timeouts } = run('device', false, false, 0);
  assert.equal(result.status, 0, result.stderr);
  assert.match(timeouts, /--kill-after=10s 30m \.\/gradlew connectedPlayDebugAndroidTest/);
  assert.match(timeouts, /--kill-after=10s 30m \.\/gradlew connectedFullDebugAndroidTest/);
  assert.match(timeouts, /--kill-after=10s 22m bash scripts\/perf-compare\.sh/);
  assert.match(timeouts, /perf-compare\.sh[\s\S]*--kill-after=5s 2m bash scripts\/check-rust-emulator\.sh/);
});

test('a failed test remains failed; unavailable emulator skips later phases', () => {
  const { result, phases } = run('offline');
  assert.equal(result.status, 1, result.stderr);
  assert.match(phases, /connectedPlayDebugAndroidTest/);
  assert.doesNotMatch(phases, /connectedFullDebugAndroidTest|perf/);
  assert.match(result.stderr, /Emulator unavailable/);
});

test('the ARM64 check requires the requested ABI and a non-empty successful run', () => {
  const root = mkdtempSync(join(tmpdir(), 'parem-abi-'));
  try {
    mkdirSync(join(root, 'app/build/smoke-diagnostics'), { recursive: true });
    writeFileSync(join(root, 'adb'), `#!/bin/sh
case "$*" in
  "shell getprop ro.product.cpu.abilist") echo "$AVAILABLE" ;;
  "install "*"app-play-debug.apk") test "$*" = "install --no-incremental -r -t --abi arm64-v8a app/build/outputs/apk/play/debug/app-play-debug.apk" ;;
  "install "*"androidTest.apk") exit 0 ;;
  "shell dumpsys package "*) echo "primaryCpuAbi=$INSTALLED" ;;
  "shell am instrument "*) echo "$REPORT" ;;
  *) exit 2 ;;
esac
`, { mode: 0o755 });
    function check(report, installed = 'arm64-v8a', available = 'x86_64,arm64-v8a') {
      return spawnSync('bash', [resolve('scripts/check-rust-emulator.sh')], {
        cwd: root,
        env: { ...process.env, PATH: `${root}:${process.env.PATH}`, PAREM_INCIDENT_MONITORED: '1',
          AVAILABLE: available, INSTALLED: installed, REPORT: report },
      }).status;
    }
    assert.equal(check('OK (5 tests)'), 0);
    assert.equal(check('OK (5 tests)', 'x86_64'), 1);
    assert.equal(check('OK (0 tests)'), 1);
    assert.equal(check('FAILURES!!!'), 1);
    assert.equal(check('FAILURES!!!', 'x86_64', 'x86_64'), 0);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('an online emulator continues full and performance checks after test failure', () => {
  const { result, phases } = run('device');
  assert.equal(result.status, 1, result.stderr);
  assert.match(phases, /connectedFullDebugAndroidTest/);
  assert.match(phases, /perf/);
});

test('stress run fails immediately when package clear cannot reach the emulator', () => {
  const { result } = run('offline', true);
  assert.equal(result.status, 1, result.stderr);
  assert.match(result.stderr, /package clear failed/);
  assert.match(result.stdout, /DRAWER_STRESS failed=1 of=2/);
});

test('a stuck diagnostic is bounded and cannot suppress the original failure', () => {
  const { result } = run('offline', false, true);
  assert.equal(result.status, 1, result.stderr);
  assert.match(result.stderr, /Emulator unavailable/);
});


test('Play timeout skips Full and performance instead of overlapping instrumentation', () => {
  for (const status of [124, 137]) {
    const { result, phases } = run('device', false, false, status);
    assert.equal(result.status, 1, result.stderr);
    assert.doesNotMatch(phases, /connectedFullDebugAndroidTest|perf/);
    assert.match(result.stderr, /Play timed out; skipping Full/);
  }
});


test('filtered legs pass the exact annotation filter to both suites', () => {
  const { result, phases } = run('device', false, false, 0, 'false');
  assert.equal(result.status, 0, result.stderr);
  const filter = '-Pandroid.testInstrumentationRunnerArguments.notAnnotation=com.parem.launcher.SingleDevice';
  assert.ok(phases.includes(`connectedPlayDebugAndroidTest ${filter}`));
  assert.ok(phases.includes(`connectedFullDebugAndroidTest ${filter}`));
});

test('the single-device leg runs all cases and failed inventory blocks execution', () => {
  const all = run('device', false, false, 0, 'true');
  assert.equal(all.result.status, 0, all.result.stderr);
  assert.doesNotMatch(all.phases, /notAnnotation/);
  const bad = run('device', false, false, 0, 'false', 1);
  assert.equal(bad.result.status, 1);
  assert.doesNotMatch(bad.phases, /connectedPlayDebugAndroidTest|connectedFullDebugAndroidTest/);
  assert.match(bad.result.stderr, /Play discovery inventory failed/);
});

test('a Play-only leg runs the Play inventory and suite and nothing of Full', () => {
  const { result, phases } = run('device', false, false, 0, 'true', 0, 'false', 'false');
  assert.equal(result.status, 0, result.stderr);
  assert.match(phases, /inventory-Play/);
  assert.match(phases, /connectedPlayDebugAndroidTest/);
  assert.doesNotMatch(phases, /inventory-Full|connectedFullDebugAndroidTest|perf/);
});

test('an invalid Full selection, or performance without Full, fails before any test', () => {
  for (const [perf, full, message] of [['false', 'maybe', /Invalid Full flavour selection/], ['true', 'false', /needs the Full suite/]]) {
    const { result, phases } = run('device', false, false, 0, 'true', 0, perf, full);
    assert.equal(result.status, 1);
    assert.equal(phases, '');
    assert.match(result.stderr, message);
  }
});
