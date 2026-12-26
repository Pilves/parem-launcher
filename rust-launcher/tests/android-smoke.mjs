#!/usr/bin/env node
// Run from rust-launcher after building the normal debug APK:
//   node tests/android-smoke.mjs --serial emulator-5554 [--apk path] [--resize]
// Use an unlocked, disposable, English emulator with one user and no Rust
// launcher install or retained data. ADB can point to an absolute executable
// wrapper, e.g. one running docker exec -i <container> adb "$@" (stdin needed).
// No HOME intent, role assignment, permission grant, data clear or log clear.
// The optional display override is restored even if the UI check fails.
import { execFileSync } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { isAbsolute, join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const PKG = 'com.parem.launcher.rust';
const ACTIVITY = 'com.parem.launcher.MainActivity';
const USAGE = 'node tests/android-smoke.mjs --serial emulator-5554 [--apk path] [--resize]';
const standardApk = resolve(import.meta.dirname, '../target/apk/parem-rust-debug.apk');

function requireThat(condition, message) {
  if (!condition) throw new Error(message);
}

export function options(argv) {
  let serial, apk, resize = false;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--serial' && !serial) serial = argv[++i];
    else if (argv[i] === '--apk' && !apk) {
      requireThat(argv[i + 1] && !argv[i + 1].startsWith('-'), USAGE);
      apk = resolve(argv[++i]);
    } else if (argv[i] === '--resize' && !resize) resize = true;
    else throw new Error(USAGE);
  }
  requireThat(/^emulator-[1-9]\d{0,4}$/.test(serial) && Number(serial.slice(9)) <= 65535,
    'An explicit emulator serial is required. ' + USAGE);
  return { serial, apk: apk ?? standardApk, resize };
}

export function checkApk(badging) {
  const packageNames = [...badging.matchAll(/^package: name='([^']+)'/gm)];
  requireThat(packageNames.length === 1 && packageNames[0][1] === PKG &&
    /^application-debuggable$/m.test(badging) &&
    badging.includes(`launchable-activity: name='${ACTIVITY}'`) &&
    /^uses-permission: name='android\.permission\.INTERNET'/m.test(badging) &&
    /^native-code: '/m.test(badging),
  'Expected the standard debuggable Rust launcher APK. Release, isolated and other packages are refused.');
}

function emptyInstall(shell) {
  const list = shell('pm', 'list', 'packages', '-u', '--user', '0').split('\n');
  requireThat(list.includes('package:android') && list.every(line => /^package:[\w.]+$/.test(line)),
    'Package inventory was incomplete.');
  requireThat(!list.includes('package:' + PKG), 'Rust launcher already installed or has retained data.');
}

function guard(serial, adb, shell) {
  requireThat(adb(['get-serialno']) === serial, 'ADB selected a different serial.');
  requireThat(shell('getprop', 'ro.kernel.qemu') === '1' || shell('getprop', 'ro.boot.qemu') === '1',
    'The target does not identify itself as an Android emulator.');
  requireThat(shell('getprop', 'sys.boot_completed') === '1', 'Wait for the emulator to finish booting.');
  const users = shell('pm', 'list', 'users');
  requireThat(/^Users:\s*UserInfo\{0:[^}\n]*\}(?:\s+running)?$/.test(users) &&
    shell('am', 'get-current-user') === '0', 'Requires just the owner user on a disposable emulator.');
  const configured = shell('settings', 'get', 'system', 'system_locales');
  const locale = configured && configured !== 'null' ? configured
    : shell('getprop', 'persist.sys.locale') || shell('getprop', 'ro.product.locale');
  requireThat(/^en(?:[-_,]|$)/i.test(locale), 'Use an English emulator.');
  emptyInstall(shell);
}

function ownership(shell, sha) {
  const path = shell('pm', 'path', '--user', '0', PKG).match(/^package:(\/data\/app\/[\w.+=~/-]+\/base\.apk)$/)?.[1];
  requireThat(path && shell('sha256sum', path).split(/\s+/)[0] === sha,
    'Cannot prove the installed APK is the one supplied. Refusing to remove it.');
  return path;
}

// Keep installation and teardown in one place. Stream exactly the APK checked
// on the host. -R rejects replacement if another install raced our inventory.
export async function freshInstall(serial, bytes, badging, invoke, exercise) {
  options(['--serial', serial]);
  checkApk(badging);
  const adb = (args, input) => invoke(['-s', serial, ...args], input).replaceAll('\r', '').trim();
  const shell = (...args) => adb(['shell', ...args.map(String)]);
  guard(serial, adb, shell);
  const sha = createHash('sha256').update(bytes).digest('hex');
  const result = adb(['shell', '-T', 'pm', 'install', '-R', '-t', '-S', String(bytes.length)], bytes);
  requireThat(result === 'Success', 'Fresh install failed. ' + result.slice(0, 180));
  let installed;
  try {
    installed = ownership(shell, sha);
    await exercise(shell);
  } finally {
    const current = ownership(shell, sha);
    requireThat(!installed || installed === current, 'The install changed during the test. Refusing to remove it.');
    requireThat(adb(['uninstall', PKG]) === 'Success', 'Failed to uninstall the smoke APK.');
    emptyInstall(shell);
  }
}

function decode(source) {
  return source.replace(/&(amp|quot|apos|lt|gt|#\d+|#x[\da-f]+);/gi, (_, entity) => {
    if (entity.startsWith('#')) return String.fromCodePoint(Number(entity.slice(1).replace(/^x/i, '0x')));
    return { amp: '&', lt: '<', gt: '>', apos: "'", quot: '"' }[entity];
  });
}

// uiautomator emits one XML element per view. Only use the launcher's own
// enabled, on-screen nodes, never similarly named system permission buttons.
export function nodes(xml) {
  if (!xml.includes('</hierarchy>')) return [];
  const found = [];
  for (const [, attributes] of xml.matchAll(/<node\b([^>]*)>/g)) {
    const a = Object.fromEntries([...attributes.matchAll(/([\w-]+)="([^"]*)"/g)]
      .map(([, key, value]) => [key, decode(value)]));
    if (a.package !== PKG || a.enabled !== 'true') continue;
    const rect = a.bounds?.match(/^\[(\d+),(\d+)\]\[(\d+),(\d+)\]$/);
    if (!rect) continue;
    const [x, y, right, bottom] = rect.slice(1).map(Number);
    if (x >= right || y >= bottom) continue;
    found.push({
      type: a.class?.split('.').at(-1), text: a.text ?? '', desc: a['content-desc'] ?? '',
      clickable: a.clickable === 'true', scrollable: a.scrollable === 'true',
      focused: a.focused === 'true', x, y, width: right - x, height: bottom - y,
    });
  }
  return found;
}

// Never print the hierarchy or interact with a window outside the preview.
// An empty result can mean a failed dump, a system dialog or an app exit.
export function missingScreen(xml) {
  if (!xml.includes('</hierarchy>')) return 'incomplete UI dump';
  if (xml.includes('resource-id="android:id/aerr_')) {
    if (xml.includes('System UI')) return 'System UI error dialog';
    // Say whether it is ours without printing another app's name.
    const owner = /text="Parem/.test(xml) ? 'Parem' : 'another app';
    const kind = /respond/.test(xml) ? 'not responding' : 'stopped';
    return `Android app error dialog, ${owner} ${kind}`;
  }
  if (xml.includes(`package="${PKG}"`)) return 'no enabled launcher views';
  if (xml.includes('package="com.android.systemui"')) return 'System UI in front';
  return xml.includes('<node ') ? 'another window in front' : 'empty UI dump';
}

// A busy emulator can say that another app, usually its own launcher, isn't
// responding. That dialog covers Parem for good. Return the middle of its Wait
// button. A dialog about Parem stays, so the test fails on it.
export function otherAppBusy(xml) {
  if (!/^Android app error dialog, another app not|^System UI error/.test(missingScreen(xml))) return;
  const wait = xml.match(/<node\b[^>]*resource-id="android:id\/aerr_wait"[^>]*>/)?.[0];
  const rect = wait?.match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/)?.slice(1).map(Number);
  return rect && [(rect[0] + rect[2]) >> 1, (rect[1] + rect[3]) >> 1];
}

const label = (tree, text) => tree.find(n => n.text === text || n.desc === text);
// A Settings topic carries its hint after the label: "Calm\n\nFocus, …".
const button = (tree, text) => tree.find(n => n.clickable &&
  (n.text === text || n.text?.startsWith(text + '\n') || n.desc === text));
const edit = tree => tree.find(n => n.type === 'EditText' && n.desc === 'Search apps…');
// The newer Home action has the same words as the onboarding heading.
// Requiring the empty app slot keeps the two screens distinct.
const home = tree => label(tree, 'Add shortcut') &&
  (button(tree, 'Make Parem your home screen') || button(tree, 'Set as default launcher'));
// Android 10 includes the switch state in the content description.
const focusRow = tree => button(tree, 'Focus mode') || button(tree, 'Focus mode, Off');
const clearButton = tree => button(tree, 'Clear search') || button(tree, 'Clear query');
const drawer = tree => edit(tree) && tree.some(n => n.type === 'ListView');
const calc = tree => drawer(tree) && edit(tree).text === '2+2' && label(tree, '= 4');
const titles = tree => {
  const list = tree.find(n => n.type === 'ListView');
  return list ? tree.filter(n => n.type === 'TextView' && n.y >= list.y && n.text).map(n => n.text) : [];
};

// An English emulator's app inventory varies between system images. Use a
// visible label and take a prefix that should remove another visible row.
export function searchPair(tree) {
  const labels = titles(tree);
  for (const wanted of labels) {
    const prefix = wanted.match(/^[a-z]{2,4}/i)?.[0].toLowerCase();
    if (!prefix) continue;
    // Keep the drawer's recent-install marker in both exact label checks.
    const removed = labels.find(s => /^[a-z]+(?: ✦)?$/i.test(s) && !s.toLowerCase().includes(prefix));
    if (removed) return { wanted, removed, prefix };
  }
  throw new Error('Need at least two distinct visible Latin app names on this emulator.');
}

function point(node, fraction = 0.5) {
  return [Math.floor(node.x + node.width / 2), Math.floor(node.y + node.height * fraction)];
}

export async function resized(shell, check) {
  const size = () => {
    const parsed = shell('wm', 'size').match(/^Physical size: (\d+x\d+)(?:\nOverride size: (\d+x\d+))?$/);
    requireThat(parsed, 'Could not identify the original display size.');
    return { original: parsed[2] ?? 'reset', current: parsed[2] ?? parsed[1] };
  };
  const before = size();
  const smaller = before.current.split('x').map(n => Math.floor(Number(n) * 0.9)).join('x');
  try {
    shell('wm', 'size', smaller);
    requireThat(size().current === smaller, 'The emulator did not resize.');
    await check();
  } finally {
    shell('wm', 'size', before.original);
    requireThat(size().current === before.current, 'Failed to restore the original emulator display size.');
  }
}

export async function exerciseUi(shell, resize, stopped = () => false) {
  const temp = '/data/local/tmp/parem-smoke-' + randomUUID() + '.xml';
  const inspect = () => shell(`uiautomator dump ${temp} >/dev/null && cat ${temp}; rm -f ${temp}`);
  const input = (...args) => shell('input', ...args);
  const tap = node => input('tap', ...point(node));
  const swipe = node => input('swipe', ...point(node, 0.78), ...point(node, 0.31), 360);

  async function wait(step, matches, scroll = false) {
    let until = performance.now() + 25_000;
    let summary = 'no launcher nodes';
    let swipes = 0;
    let dismissed = 0;
    do {
      requireThat(!stopped(), 'Interrupted while waiting for ' + step);
      const xml = inspect();
      const tree = nodes(xml);
      if (matches(tree)) return tree;
      const busy = otherAppBusy(xml);
      if (busy && dismissed++ < 3) {
        console.log(`Another app was not responding while waiting for ${step}. Chose Wait.`);
        input('tap', ...busy);
        until = performance.now() + 25_000;
      }
      const container = tree.find(n => n.type === 'ScrollView' && n.scrollable);
      if (scroll && container && swipes++ < 3) swipe(container);
      summary = tree.length
        ? `${tree.length} launcher nodes, ${titles(tree).length} list labels, search field ${edit(tree) ? 'present' : 'absent'}`
        : missingScreen(xml);
      await delay(250);
    } while (performance.now() < until);
    const state = shell(`pidof ${PKG} >/dev/null && echo running || echo stopped`);
    // Android's own record of what failed and why, not the log around it.
    const cause = summary.startsWith('Android app error dialog')
      ? shell("logcat -d -b main,system,crash | grep -E 'ANR in |Reason: |FATAL EXCEPTION|Process: ' | cut -c1-200 | tail -n 6 || true")
      : '';
    throw new Error(`Timed out waiting for ${step} (${summary}, launcher process ${state}).${cause && '\n' + cause}`);
  }

  function launch() {
    const started = shell('am', 'start', '-W', '-a', 'android.intent.action.MAIN',
      '-c', 'android.intent.category.LAUNCHER', '-n', `${PKG}/${ACTIVITY}`);
    requireThat(/^Status: ok$/m.test(started), 'Could not launch the Rust activity.');
  }
  launch();
  let tree = await wait('first-run setup', t => button(t, 'Not now'), true);
  tap(button(tree, 'Not now'));
  tree = await wait('optional setup', t => button(t, 'Done'), true);
  tap(button(tree, 'Done'));
  tree = await wait('Home', home);
  console.log('Onboarding reached Home without changing defaults.');

  // A focused editor accepts injected keys even if the IME never opens.
  // Respect emulators configured to use just their physical keyboard.
  const expectIme = shell('settings', 'get', 'secure', 'show_ime_with_hard_keyboard') === '1' ||
    /-(?:nokeys|keyshidden)-/.test(shell('am', 'get-config').split('\n')[0]);
  const ready = t => drawer(t) && edit(t).focused && titles(t).length >= 2 &&
    (!expectIme || /\bmInputShown=true\b/.test(shell('dumpsys input_method | grep -m1 mInputShown=')));
  // A new user swipes up on the words themselves. The tip is tappable, so
  // without a pass-through it would swallow the stroke.
  const swipeTip = button(tree, 'Swipe up from the middle for apps');
  requireThat(swipeTip, 'Expected the swipe tip on the first Home.');
  input('swipe', ...point(swipeTip), ...point(tree[0], 0.31), 360);
  tree = await wait(expectIme ? 'drawer with apps and keyboard' : 'drawer with apps', ready);
  input('text', '2+2');
  tree = await wait('calculator result', calc);
  if (resize) {
    const width = tree[0].width;
    await resized(shell, () => wait('resized calculator', t => calc(t) && t[0].width !== width));
    tree = await wait('restored calculator', t => calc(t) && t[0].width === width);
  }
  const clear = clearButton(tree);
  requireThat(clear, 'Calculator result has no clear button.');
  tap(clear);
  tree = await wait('cleared drawer', t => drawer(t) && edit(t).focused && !clearButton(t) && titles(t).length >= 2);
  const { wanted, removed, prefix } = searchPair(tree);
  // A leading space suppresses automatic single-match launch. Never submit it.
  input('text', '%s' + prefix);
  await wait('filtered drawer', t => drawer(t) && edit(t).text.toLowerCase() === ' ' + prefix &&
    titles(t).includes(wanted) && !titles(t).includes(removed));
  console.log('Drawer, calculator' + (resize ? ', display resize' : '') + ' and app filtering passed.');

  // On a software keyboard the first Back can be consumed by the IME.
  async function backHome() {
    for (let i = 0; i < 3; i++) {
      input('keyevent', 'KEYCODE_BACK');
      const current = await wait('Back in drawer or Home', t => drawer(t) || home(t));
      if (home(current)) return current;
    }
    throw new Error('Back did not return to Home.');
  }
  tree = await backHome();
  if (expectIme) {
    // Interrupt the opening drawer without changing the default launcher.
    swipe(tree[0]);
    launch();
    // am start -W can return before the existing activity has laid out
    // Home. Use the new screen's bounds once it can receive the swipe.
    tree = await wait('Home after interrupting drawer startup', home);
    swipe(tree[0]);
    await wait('reopened drawer with keyboard', ready);
    await backHome();
    console.log('The keyboard opened again after leaving during startup.');
  }
  // Inject the whole sequence while Home has focus. The first key opens
  // the drawer and the remaining keys must reach the field immediately.
  input('text', '2+2');
  await wait('hardware calculator from Home', t => calc(t) && edit(t).focused);
  tree = await backHome();
  console.log('Rapid keyboard input from Home reached the focused drawer.');
  // The first-run tip shows together with the default prompt. Long press
  // hides the prompt on this install and leaves the tip.
  const prompt = button(tree, 'Make Parem your home screen') || button(tree, 'Set as default launcher');
  const hintText = 'Long press the background for settings';
  requireThat(prompt && button(tree, hintText), 'Expected the default Home prompt and the hold tip.');
  input('swipe', ...point(prompt), ...point(prompt), 850);
  tree = await wait('first-run tip after hiding the prompt', t => button(t, hintText) && !home(t));
  const hint = button(tree, hintText);
  input('swipe', ...point(hint), ...point(hint), 850);
  tree = await wait('Home menu', t => button(t, 'Widgets') && button(t, 'Settings') && button(t, 'Focus for 25 min'), true);
  tap(button(tree, 'Widgets'));
  await wait('widgets without a heading', t => button(t, 'Add widget') &&
    !t.some(n => n.text === 'Widget space') && !button(t, 'Widgets'), true);
  input('keyevent', 'KEYCODE_BACK');
  tree = await wait('Home after Widget space', t => label(t, 'Add shortcut') &&
    !label(t, 'Widget space'));
  console.log('Widget space opened and returned to Home without changing gestures.');
  // The guidance row has gone, leaving its former position on the background.
  input('swipe', ...point(hint), ...point(hint), 850);
  tree = await wait('Home menu', t => button(t, 'Settings'), true);
  tap(button(tree, 'Settings'));
  tree = await wait('Settings', t => button(t, 'Calm'), true);
  tap(button(tree, 'Calm'));
  tree = await wait('Calm', focusRow, true);
  tap(focusRow(tree));
  tree = await wait('Focus dialog', t => button(t, 'Start…'));
  tap(button(tree, 'Start…'));
  await wait('Focus duration', t => label(t, 'Duration') && t.some(n => n.type === 'NumberPicker'));
  input('keyevent', 'KEYCODE_BACK');
  await wait('cancelled duration', t => button(t, 'Start…'));
  input('keyevent', 'KEYCODE_BACK');
  await wait('dismissed Focus dialog', t => focusRow(t) && !button(t, 'Start…'));
  input('keyevent', 'KEYCODE_BACK');
  await wait('Settings root', t => button(t, 'Home screen') && button(t, 'Calm') &&
    button(t, 'About Parem Launcher'));
  console.log('Home menu, Focus duration cancellation and Settings Back passed.');
}

function command(program, args, input) {
  try {
    return execFileSync(program, args, {
      input, encoding: 'utf8', maxBuffer: 4 * 1024 * 1024, timeout: input ? 90_000 : 25_000,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
  } catch (error) {
    // stdout can contain a complete UI snapshot, package inventory or APK data.
    const reason = error.stderr?.trim().slice(-200) || error.code || 'exit ' + error.status;
    throw new Error(`${program} ${args.slice(0, 4).join(' ')} failed (${reason}).`);
  }
}

async function main() {
  const args = options(process.argv.slice(2));
  const sdk = process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT;
  requireThat(sdk, 'Set ANDROID_HOME to the SDK used for the launcher build.');
  const adb = process.env.ADB ?? join(sdk, 'platform-tools/adb');
  requireThat(isAbsolute(adb), 'ADB must be an absolute executable path.');
  const bytes = readFileSync(args.apk);
  const badging = command(join(sdk, 'build-tools/36.0.0/aapt2'), ['dump', 'badging', args.apk]);
  requireThat(readFileSync(args.apk).equals(bytes), 'The APK changed during verification.');
  let stopped = false;
  for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => { stopped = true; });
  await freshInstall(args.serial, bytes, badging, (a, data) => command(adb, a, data),
    shell => exerciseUi(shell, args.resize, () => stopped));
  console.log('Smoke passed. Removed the test installation.');
}

if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) {
  main().catch(error => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
