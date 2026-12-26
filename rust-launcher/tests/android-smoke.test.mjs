// Host only. The Android command transport is injected and must never be reached
// on an unsafe invocation. Run with node --test tests/android-smoke.test.mjs.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { checkApk, exerciseUi, freshInstall, missingScreen, nodes, options, otherAppBusy, resized, searchPair } from './android-smoke.mjs';

const pkg = 'com.parem.launcher.rust';
const serial = 'emulator-5554';
const apk = Buffer.from('fake APK');
const sha = createHash('sha256').update(apk).digest('hex');
const path = '/data/app/~~a-3=/com.parem.launcher.rust-x_4==/base.apk';
const badging = `package: name='${pkg}' versionCode='1'
application-debuggable
launchable-activity: name='com.parem.launcher.MainActivity' label='' icon=''
uses-permission: name='android.permission.INTERNET'
native-code: 'x86_64'`;

test('requires a single explicit emulator and the ordinary debuggable Rust application', () => {
  for (const args of [[], ['--serial'], ['--serial', 'usb123'], ['--serial', 'localhost:5555'],
    ['--serial', 'emulator-70000'], ['--serial', serial, '--serial', serial], ['--force']]) {
    assert.throws(() => options(args));
  }
  assert.equal(options(['--serial', serial]).serial, serial);
  assert.equal(options(['--resize', '--serial', serial]).resize, true);
  assert.doesNotThrow(() => checkApk(badging));
  for (const invalid of [badging.replace(pkg, 'com.parem.launcher'), badging.replace('application-debuggable', ''),
    badging.replace('MainActivity', 'Other'), badging.replace('INTERNET', 'OTHER'), badging.replace('native-code:', '')]) {
    assert.throws(() => checkApk(invalid));
  }
});

function device(overrides = {}) {
  const calls = [];
  let installed = false;
  const invoke = (args, input) => {
    assert.deepEqual(args.slice(0, 2), ['-s', serial]);
    const cmd = args.slice(2).join(' ');
    calls.push(cmd);
    if (Object.hasOwn(overrides, cmd)) return overrides[cmd];
    switch (cmd) {
      case 'get-serialno': return serial;
      case 'shell getprop ro.kernel.qemu': return '1';
      case 'shell getprop ro.boot.qemu': return '';
      case 'shell getprop sys.boot_completed': return '1';
      case 'shell pm list users': return 'Users:\r\n\tUserInfo{0:Owner:c13} running\r\n';
      case 'shell am get-current-user': return '0';
      case 'shell settings get system system_locales': return 'null';
      case 'shell getprop persist.sys.locale': return 'en-US';
      case 'shell pm list packages -u --user 0':
        return 'package:android\npackage:com.parem.launcher' + (installed ? '\npackage:' + pkg : '');
      case 'shell -T pm install -R -t -S ' + apk.length:
        assert.deepEqual(input, apk);
        assert.equal(installed, false);
        installed = true;
        return 'Success\n';
      case 'shell pm path --user 0 ' + pkg:
        assert.equal(installed, true);
        return 'package:' + path;
      case 'shell sha256sum ' + path: return sha + '  ' + path;
      case 'uninstall ' + pkg:
        assert.equal(installed, true);
        installed = false;
        return 'Success\n';
      default: assert.fail('Unexpected device command ' + cmd);
    }
  };
  return { calls, invoke };
}

test('wrong serial, hardware, another user, non-English and retained app data fail before any install', async () => {
  for (const overrides of [
    { 'get-serialno': 'emulator-5556' },
    { 'shell getprop ro.kernel.qemu': '0' },
    { 'shell getprop sys.boot_completed': '' },
    { 'shell am get-current-user': '10' },
    { 'shell pm list users': 'Users:\nUserInfo{0:Owner:13} running\nUserInfo{10:Second:13}' },
    { 'shell settings get system system_locales': 'et-EE,en-US' },
    { 'shell pm list packages -u --user 0': '' },
    { 'shell pm list packages -u --user 0': 'package:android\npackage:' + pkg },
  ]) {
    const { invoke, calls } = device(overrides);
    await assert.rejects(freshInstall(serial, apk, badging, invoke, () => assert.fail('UI started prematurely')));
    assert.equal(calls.some(c => /install|input|start/.test(c)), false);
  }
  const { invoke, calls } = device();
  await assert.rejects(freshInstall(serial, apk, '', invoke, () => {}));
  assert.deepEqual(calls, []);
});

test('never uninstall on an install race or a different installed APK, even under the same name', async () => {
  for (const overrides of [
    { ['shell -T pm install -R -t -S ' + apk.length]: 'Failure [INSTALL_FAILED_ALREADY_EXISTS]' },
    { ['shell sha256sum ' + path]: 'unknown apk' },
  ]) {
    const { invoke, calls } = device(overrides);
    await assert.rejects(freshInstall(serial, apk, badging, invoke, () => assert.fail('Unexpected launch')));
    assert.equal(calls.includes('uninstall ' + pkg), false);
  }
  const answers = {};
  const { invoke, calls } = device(answers);
  await assert.rejects(freshInstall(serial, apk, badging, invoke, () => {
    answers['shell pm path --user 0 ' + pkg] = 'package:' + path.replace('a-3', 'other');
    answers['shell sha256sum ' + path.replace('a-3', 'other')] = sha;
  }), /install changed/);
  assert.equal(calls.includes('uninstall ' + pkg), false);
});

test('remove only our install on both success and failure', async () => {
  for (const fails of [false, true]) {
    const { invoke, calls } = device();
    const run = freshInstall(serial, apk, badging, invoke, () => {
      if (fails) throw new Error('test failure');
    });
    if (fails) await assert.rejects(run, /test failure/);
    else await run;
    assert.equal(calls.filter(c => c === 'uninstall ' + pkg).length, 1);
    assert.equal(calls.at(-1), 'shell pm list packages -u --user 0');
  }
});

test('optional display test restores the exact original override on failure', async () => {
  for (const previous of ['reset', '800x1600']) {
    let current = previous;
    const shell = (...args) => {
      assert.deepEqual(args.slice(0, 2), ['wm', 'size']);
      if (args[2]) current = args[2];
      return 'Physical size: 1080x2400' + (current === 'reset' ? '' : '\nOverride size: ' + current);
    };
    await assert.rejects(resized(shell, () => {
      assert.notEqual(current, previous);
      throw new Error('bad layout');
    }), /bad layout/);
    assert.equal(current, previous);
  }
});

const xml = (...children) => '<hierarchy>' + children.join('') + '</hierarchy>';
const node = (text, type = 'TextView', desc = '', top = 100) =>
  `<node package="${pkg}" class="android.widget.${type}" text="${text}" content-desc="${desc}" enabled="true" clickable="true" focused="true" bounds="[10,${top}][210,${top + 80}]"/>`;

test('empty-screen diagnostics distinguish system failures without exposing UI contents', () => {
  assert.equal(missingScreen(''), 'incomplete UI dump');
  assert.equal(missingScreen(xml()), 'empty UI dump');
  assert.equal(missingScreen(xml(node('private').replace(pkg, 'other.app'))), 'another window in front');
  assert.equal(missingScreen(xml(node('private').replace(pkg, 'com.android.systemui'))), 'System UI in front');
  const alert = '<node package="android" resource-id="android:id/aerr_wait" text="Wait"/>';
  const dialog = text => missingScreen(xml(alert, node(text).replace(pkg, 'android')));
  assert.equal(dialog('Messages isn&apos;t responding'), 'Android app error dialog, another app not responding');
  assert.equal(dialog('Parem Rust keeps stopping'), 'Android app error dialog, Parem stopped');
  assert.equal(missingScreen(xml(alert, node('System UI').replace(pkg, 'android'))), 'System UI error dialog');
  assert.equal(missingScreen(xml(node('private').replace('enabled="true"', 'enabled="false"'))), 'no enabled launcher views');
});

test('only a dialog about another app that is busy gets a tap on Wait', () => {
  const button = '<node package="android" resource-id="android:id/aerr_wait" text="Wait" bounds="[100,1200][301,1300]"/>';
  const dialog = (text, ...rest) => xml(node(text).replace(pkg, 'android'), ...rest);
  assert.deepEqual(otherAppBusy(dialog('Pixel Launcher isn&apos;t responding', button)), [200, 1250]);
  assert.deepEqual(otherAppBusy(dialog('System UI isn&apos;t responding', button)), [200, 1250]);
  assert.equal(otherAppBusy(dialog('Parem Rust isn&apos;t responding', button)), undefined);
  // A crash has no Wait button, and Parem's own views need no help.
  const close = button.replace('aerr_wait', 'aerr_close');
  assert.equal(otherAppBusy(dialog('Messages keeps stopping', close)), undefined);
  assert.equal(otherAppBusy(xml(node('Not now'))), undefined);
});

test('selectors decode XML and exclude system, disabled, clipped and truncated nodes', () => {
  const item = node('A &amp; B&#10;C');
  const tree = nodes(xml(item, item.replace('enabled="true"', 'enabled="false"'),
    item.replace(pkg, 'android'), item.replace('[210,', '[10,')));
  assert.equal(tree.length, 1);
  assert.equal(tree[0].text, 'A & B\nC');
  assert.deepEqual(nodes(item), []);
  const apps = nodes(xml(node('', 'ListView'), node('Calendar', 'TextView', '', 300), node('Clock', 'TextView', '', 420)));
  assert.deepEqual(searchPair(apps), { wanted: 'Calendar', removed: 'Clock', prefix: 'cale' });
});

test('a fresh drawer can mark every app as recently installed', () => {
  const drawer = (...labels) => nodes(xml(node('', 'ListView'),
    ...labels.map((text, i) => node(text, 'TextView', '', 300 + 100 * i))));
  assert.deepEqual(searchPair(drawer('Calendar ✦', 'Camera ✦', 'Clock ✦')),
    { wanted: 'Calendar ✦', removed: 'Camera ✦', prefix: 'cale' });
  assert.throws(() => searchPair(drawer('Calendar ✦', 'Calendar')), /two distinct/);
});

for (const [action, clear, focus, keyboard, showWithHardware, imeChecks] of [
  ['Set as default launcher', 'Clear search', 'Focus mode', 'keysexposed-qwerty', '0', 0],
  ['Make Parem your home screen', 'Clear query', 'Focus mode', 'keysexposed-qwerty', '1', 1],
  ['Make Parem your home screen', 'Clear query', 'Focus mode, Off', 'keyshidden-nokeys', 'null', 2],
]) test(`UI walk with "${action}" and "${focus}" only touches expected controls and never submits a query`, async () => {
  const firstHome = xml(node(action), node('Add shortcut'), node('Swipe up from the middle for apps', 'TextView', '', 500));
  const hold = node('Long press the background for settings', 'TextView', '', 500);
  const home = xml(node(action), node('Add shortcut'), hold);
  const returnedHome = xml(node(action, 'TextView', '', 180), node('Add shortcut'), hold);
  const tips = xml(node('Add shortcut'), hold);
  const search = (text, ...rows) => xml(node(text, 'EditText', 'Search apps…'), node('', 'ListView', '', 300),
    ...rows.map(label => node(label, 'TextView', '', 360)));
  const drawer = search('', 'Calendar', 'Clock');
  const settings = xml(node('', 'LinearLayout', focus));
  const snapshots = [
    xml(node('Make Parem your home screen'), node('Not now')), xml(node('Done')), firstHome, drawer,
    // Focus can arrive before the software keyboard is visible.
    ...(imeChecks === 2 ? [drawer] : []),
    xml(node('2+2', 'EditText', 'Search apps…'), node('×', 'TextView', clear), node('= 4'), node('', 'ListView')),
    drawer, search(' cale', 'Calendar'), drawer, home,
    // The old drawer can still be on screen when the second launch returns.
    ...(imeChecks ? [drawer, returnedHome, drawer, home] : []),
    xml(node('2+2', 'EditText', 'Search apps…'), node('= 4'), node('', 'ListView')), home,
    tips, xml(node('Widgets'), node('Settings'), node('Focus for 25 min')),
    xml(node('Add widget')), xml(node('Add shortcut')), xml(node('Settings')),
    xml(node('Calm&#10;&#10;Focus, screen time')), settings, xml(node('Start…'), node('Schedule')),
    xml(node('Duration'), node('', 'NumberPicker')), xml(node('Start…')), settings,
    xml(node('Home screen&#10;&#10;Number of apps'), node('Calm&#10;&#10;Focus, screen time'),
      node('About Parem Launcher&#10;&#10;Privacy')),
  ];
  const actions = [];
  let checks = 0;
  let launches = 0;
  await exerciseUi((...args) => {
    if (args.join(' ') === 'settings get secure show_ime_with_hard_keyboard') return showWithHardware;
    if (args.join(' ') === 'am get-config') return 'config: en-rUS-finger-' + keyboard + '-v34';
    if (args[0].startsWith('dumpsys input_method')) {
      assert.match(actions.at(-1), /^swipe /);
      return '  mInputShown=' + (++checks >= imeChecks);
    }
    if (args[0] === 'am') {
      launches++;
      assert.deepEqual(args.slice(-4), ['-c', 'android.intent.category.LAUNCHER', '-n', pkg + '/com.parem.launcher.MainActivity']);
      return 'Status: ok';
    }
    if (args[0].startsWith('uiautomator dump ')) return snapshots.shift();
    assert.equal(args[0], 'input');
    actions.push(args.slice(1).join(' '));
    return '';
  }, false);
  assert.equal(checks, imeChecks ? imeChecks + 1 : 0);
  assert.equal(launches, imeChecks ? 2 : 1);
  assert.deepEqual(snapshots, []);
  assert.deepEqual(actions, [
    'tap 110 140', 'tap 110 140', 'swipe 110 540 110 124 360', 'text 2+2', 'tap 110 140',
    'text %scale', 'keyevent KEYCODE_BACK', 'keyevent KEYCODE_BACK',
    ...(imeChecks ? ['swipe 110 162 110 124 360', 'swipe 110 242 110 204 360', 'keyevent KEYCODE_BACK'] : []),
    'text 2+2', 'keyevent KEYCODE_BACK', 'swipe 110 140 110 140 850', 'swipe 110 540 110 540 850',
    'tap 110 140', 'keyevent KEYCODE_BACK', 'swipe 110 540 110 540 850',
    'tap 110 140', 'tap 110 140', 'tap 110 140', 'tap 110 140',
    'keyevent KEYCODE_BACK', 'keyevent KEYCODE_BACK', 'keyevent KEYCODE_BACK',
  ]);
});
