// Host-only. Even a fully successful run below uses a synthetic transport.
import assert from 'node:assert/strict';
import test from 'node:test';
import { benchmark, distribution, frames, inputTime, installed, launch, options, priorHome, screen } from './performance.mjs';

const A = 'com.parem.launcher.perfref', B = 'com.parem.launcher.rust';
const fixture = pkg => pkg + '/com.parem.launcher.MainActivity';
const stock = 'com.android.launcher3/.Launcher';
const serial = 'emulator-5554';
const args = ['--serial', serial, '--disposable-emulator', '--out', 'new-test-output'];
const appDump = pkg => 'Package [' + pkg + '] (abc)\n  flags=[ HAS_CODE ALLOW_BACKUP ]\n' +
  '  android.permission.POST_NOTIFICATIONS\n  ' + fixture(pkg);
const launchDump = (entry, state) => 'Status: ok\nLaunchState: ' + state + '\nActivity: ' + entry + '\nTotalTime: 45\n';
const field = (pkg, text) => '<hierarchy><node package="' + pkg + '" enabled="true" focused="true" ' +
  (pkg === A ? 'class="android.widget.AutoCompleteTextView" resource-id="' + A + ':id/search_src_text"'
    : 'class="android.widget.EditText"') + ' bounds="[20,80][200,140]" text="' + text + '"/></hierarchy>';
const home = pkg => '<hierarchy><node package="' + pkg + '" enabled="true" text="Long press to select app"/></hierarchy>';
const profile = rows => '---PROFILEDATA---\nFlags,IntendedVsync,InputEventId,HandleInputStart,FrameCompleted,\n' +
  rows.map(row => row.join(',') + ',').join('\n') + '\n---PROFILEDATA---';

test('requires a single emulator, explicit disposable acknowledgement, output directory and fixed test mode', () => {
  for (const invalid of [[], args.slice(2), args.toSpliced(2, 1), args.slice(0, 3),
    ...['phone', '127.0.0.1:5555', 'emulator-0', 'emulator-65536'].map(s => args.with(1, s)),
    [...args, '--serial', serial], [...args, '--phase', 'arbitrary'], [...args, '--package', 'com.parem.launcher']]) {
    assert.throws(() => options(invalid));
  }
  assert.equal(options(args).phase, 'all');
  assert.equal(options([...args, '--quick']).quick, true);
});

test('accepts known prior Homes and verified release installs only', () => {
  for (const entry of [stock, 'com.android.launcher3/.uioverrides.QuickstepLauncher', fixture(A), fixture(B)]) {
    assert.equal(priorHome('priority=0\n' + entry), entry);
  }
  for (const entry of ['', 'android/com.android.internal.app.ResolverActivity', stock + ';id', fixture('com.parem.launcher')]) {
    assert.throws(() => priorHome(entry));
  }
  assert.equal(installed(A, appDump(A)).edition, 'full');
  for (const dump of [appDump(B), appDump(A).replace('HAS_CODE', 'DEBUGGABLE HAS_CODE'), 'Package [' + A + ']']) {
    assert.throws(() => installed(A, dump));
  }
});

test('launch state, activity, status and finite timing all matter', () => {
  const valid = launchDump(fixture(A), 'HOT');
  assert.equal(launch(valid, A, 'HOT'), 45);
  for (const bad of [valid.replace('HOT', 'WARM'), valid.replace('HOT', 'COLD'), valid.replace(A, B),
    valid.replace('ok', 'timeout'), valid.replace('45', 'NaN'), valid.replace('45', '-1')]) {
    assert.throws(() => launch(bad, A, 'HOT'));
  }
  assert.equal(screen(home(B), B), null);
  assert.throws(() => screen(field(B, 'set'), A));
  for (const pkg of [A, B]) assert.deepEqual(screen(field(pkg, 'set'), pkg), { x: 110, y: 110, text: 'set', focused: true });
});

test('uses the ordinary even-sample median and nearest-rank p95, retaining slow completions', () => {
  assert.deepEqual(distribution(Array.from({ length: 64 }, (_, i) => i + 1)),
    { count: 64, median: 32.5, mean: 32.5, p95: 61, max: 64 });
  assert.equal(inputTime('MotionEvent(eventTime=120, action=UP, x=20)', 'swipe'), 120);
  for (const code of ['47', 'KEYCODE_S']) assert.equal(inputTime('KeyEvent(eventTime=121, action=DOWN, keyCode=' + code + ')', 's'), 121);
  assert.throws(() => inputTime('KeyEvent(eventTime=121, action=DOWN, keyCode=KEYCODE_D)', 's'));
  const sample = frames(profile([
    [0, 0, 2, 99, 101], [0, 100, 0, 110, 125], [0, 100, -34, 111, 400000100],
    [0, 510000000, 78, 510000000, 520000000], [0, 520000000, 79, 530000000, 540000000],
    [0, 720000000, 0, 720000000, 730000000], [0, 750000000, 0, 750000000, 0],
  ]), [{ key: 's', ns: 100 }, { key: 'e', ns: 500000000 }]);
  assert.equal(sample.inputs[0].delayMs, 400);
  assert.equal(sample.inputs[1].extraInputFrames, 1);
  assert.deepEqual([sample.completed, sample.incomplete, sample.over100ms, sample.nonInput, sample.afterLastInput],
    [5, 1, 1, 2, 1]);
});

test('key redraw counts use a fixed device-time window and retain late completions', () => {
  const events = [{ key: 's', ns: 100 }, { key: 'e', ns: 300_000_100 }];
  const cutoff = events[1].ns + 2_200_000_000;
  const rows = [
    [0, 100, 1, 200, 201],
    [0, 300_000_100, 2, 300_000_110, 301_000_110],
    [0, cutoff - 10, 0, cutoff - 1, cutoff + 123_000_000],
  ];
  const sample = frames(profile(rows), events);
  assert.deepEqual([sample.completed, sample.over100ms, sample.afterLastInput], [3, 1, 1]);
  // One extra caret blink and an unfinished frame arrived during collection.
  rows.push([0, cutoff, 0, cutoff, cutoff + 1], [0, cutoff + 1, 0, cutoff + 2, 0]);
  assert.deepEqual(frames(profile(rows), events), sample);
});

test('each swipe uses the next unflagged frame and separately reports missing or later tags', () => {
  const swipe = [{ key: 'swipe', ns: 100 }];
  const first = [0, 100, 0, 102, 10_000_100];
  const later = [0, 100, 77, 201, 60_000_100];
  const ignored = [1, 100, 33, 101, 2_000_100];
  const missing = frames(profile([ignored, first]), swipe).inputs[0];
  assert.deepEqual([missing.id, missing.delayMs, missing.taggedMs, missing.extraInputFrames], [0, 10, null, 0]);
  const tagged = frames(profile([ignored, first, later]), swipe).inputs[0];
  assert.deepEqual([tagged.delayMs, tagged.taggedMs], [10, 60]);
  assert.throws(() => frames(profile([ignored]), swipe));
  assert.throws(() => frames(profile([first]), [{ key: 's', ns: 100 }]));
});

test('missing, flagged, reused and ambiguously timed inputs cannot disappear from the report', () => {
  const events = [{ key: 's', ns: 100 }, { key: 'e', ns: 200 }];
  for (const row of [[0, 200, 0, 205, 210], [1, 200, 8, 205, 210], [0, 200, -7, 205, 210]]) {
    assert.throws(() => frames(profile([[0, 100, -7, 105, 110], row]), events));
  }
  assert.throws(() => frames(profile([[0, 100, 1, 110, 140]]), events.toReversed()));
  assert.throws(() => frames(profile([]) + profile([]), events));
});

function emulator({ previous = stock, overrides = {} } = {}) {
  const calls = [], evidence = [];
  let active = previous, drawer = false, text = '', rows = [], id = 0;
  const invoke = argv => {
    assert.deepEqual(argv.slice(0, 2), ['-s', serial]);
    const cmd = argv.slice(2).join(' ').replace(/^shell /, '');
    calls.push(cmd);
    if (Object.hasOwn(overrides, cmd)) return overrides[cmd];
    const pkg = active.split('/')[0];
    const name = cmd.split(' ').at(-1);
    switch (cmd) {
      case 'get-serialno': return serial;
      case 'getprop ro.kernel.qemu': return '1';
      case 'getprop ro.boot.qemu': return '0';
      case 'getprop sys.boot_completed': return '1';
      case 'pm list users': return 'Users:\r\n  UserInfo{0:Owner:c13} running\r\n';
      case 'am get-current-user': return '0';
      case 'wm size': return 'Physical size: 1080x2400';
      case 'wm density': return 'Physical density: 420';
      case 'getprop ro.build.version.sdk': return '34';
      case 'getprop ro.product.cpu.abi': return 'x86_64';
      case 'settings get secure show_ime_with_hard_keyboard': return '0';
      case 'settings get global animator_duration_scale': return '1.0';
      case 'dumpsys input_method | grep mInputShown= | head -1': return 'mInputShown=false';
      case 'am start -W --activity-clear-top --activity-single-top -a android.settings.SETTINGS': return launchDump('com.android.settings/.Settings', 'HOT');
      case 'input tap 110 110': return '';
      case 'input keyevent KEYCODE_DEL KEYCODE_DEL KEYCODE_DEL': text = ''; return '';
    }
    if (cmd.startsWith('cmd package resolve-activity ')) return active;
    if (cmd.startsWith('cmd package set-home-activity ')) {
      assert.ok([stock, fixture(A), fixture(B)].includes(name));
      active = name;
      return 'Success';
    }
    if (cmd.startsWith('dumpsys package ')) return appDump(name);
    if (cmd.startsWith('pm path --user 0 ')) return 'package:/data/app/' + name + '/base.apk';
    if (cmd.startsWith('sha256sum ')) return 'b'.repeat(64) + '  ' + name;
    if (cmd.startsWith('am force-stop ')) {
      assert.ok(name === A || name === B);
      return '';
    }
    if (cmd.startsWith('am start -W -a android.intent.action.MAIN ')) {
      drawer = false;
      return launchDump(active, cmd.includes(' -n ') ? 'COLD' : 'HOT');
    }
    if (cmd.startsWith('uiautomator dump ')) return drawer ? field(pkg, text) : home(pkg);
    if (cmd.startsWith('dumpsys meminfo ')) return 'TOTAL PSS: 32000 TOTAL RSS: 45000';
    if (cmd.startsWith('dumpsys gfxinfo ')) {
      if (name === 'reset') { rows = []; return ''; }
      const last = rows.at(-1)[1];
      return 'Graphics info [' + pkg + ']\n' + profile([...rows, [0, last + 100, 0, last + 100, last + 200]]);
    }
    if (cmd.startsWith('input ') && cmd.includes(' && dumpsys input ')) {
      const now = ++id * 300000000;
      rows.push([0, now, id, now + 100, now + 20000000]);
      if (cmd.startsWith('input swipe ')) {
        drawer = true;
        text = '';
        return 'MotionEvent(eventTime=' + now + ', action=UP, x=540)';
      }
      const key = cmd.startsWith('input keyevent ') ? 'DEL' : cmd.split(' ')[2];
      text = key === 'DEL' ? text.slice(0, -1) : text + key;
      return 'KeyEvent(eventTime=' + now + ', action=DOWN, keyCode=KEYCODE_' + key.toUpperCase() + ')';
    }
    assert.fail('Unexpected emulator command ' + cmd);
  };
  const run = (extra, stop) => benchmark([...args, ...extra], invoke, (name, data) => evidence.push([name, data]), async () => {}, stop);
  return { calls, run, evidence, current: () => active };
}

test('fails closed before changing Home or stopping apps on unverified emulators', async () => {
  for (const overrides of [
    { 'get-serialno': 'emulator-5556' }, { 'getprop ro.kernel.qemu': '0' }, { 'getprop sys.boot_completed': '0' },
    { 'pm list users': 'Users: UserInfo{0:Owner:c13} running\nUserInfo{10:Second:13}' }, { 'am get-current-user': '10' },
    { ['dumpsys package ' + B]: appDump(B).replace('HAS_CODE', 'HAS_CODE DEBUGGABLE') },
    { ['dumpsys package ' + B]: appDump(B).replace('POST_NOTIFICATIONS', '') },
  ]) {
    const dev = emulator({ overrides });
    await assert.rejects(dev.run([]));
    assert.ok(!dev.calls.some(c => /set-home|force-stop|am start|^input/.test(c)));
  }
});

test('both balanced schedules reset the middle process, discard warmups and restore the exact original Home', async () => {
  const dev = emulator({ previous: fixture(B) });
  const result = await dev.run([]);
  assert.deepEqual(result.blocks.map(b => b.pkg), [A, B, B, A, B, A, A, B]);
  assert.equal(dev.current(), fixture(B));
  assert.equal(dev.calls.filter(c => c.startsWith('am force-stop')).length, 8 * 7);
  for (const summary of Object.values(result.summary)) {
    assert.deepEqual([summary.coldMs.count, summary.hotMs.count, summary.swipeNextFrameMs.count, summary.keyMs.count], [20, 60, 20, 64]);
    assert.equal(summary.swipeUntagged, 0);
    assert.deepEqual(summary.swipeTaggedMs, summary.swipeNextFrameMs);
    assert.equal(summary.setTailFrames.median, 1);
    assert.equal(summary.homePssKiB.median, 32000);
  }
  assert.equal(dev.evidence.filter(([n]) => n.endsWith('-gfx')).length, 8 * 9);
  assert.equal(new Set(dev.evidence.map(([n]) => n)).size, dev.evidence.length);
});

test('phase filters keep the original sampling rules and restore Home on interruption or an invalid launch', async () => {
  const launch = emulator();
  const result = await launch.run(['--phase', 'launch', '--quick']);
  assert.equal(result.summary[A].coldMs.count, 1);
  assert.ok(!launch.calls.some(c => /^input/.test(c)));
  const interaction = await emulator().run(['--phase', 'interaction', '--quick']);
  assert.equal(interaction.summary[B].keyMs.count, 16);
  assert.equal(interaction.summary[B].hotMs, undefined);
  const interrupted = emulator();
  await assert.rejects(interrupted.run([], () => interrupted.current() !== stock), /interrupted/);
  assert.equal(interrupted.current(), stock);
  const invalid = emulator({ overrides: {
    'am start -W -a android.intent.action.MAIN -c android.intent.category.HOME': launchDump(fixture(A), 'WARM'),
  } });
  await assert.rejects(invalid.run(['--quick']), /Expected HOT/);
  assert.equal(invalid.current(), stock);
  assert.ok(invalid.evidence.some(([name]) => name.endsWith('hot-0')));
});
