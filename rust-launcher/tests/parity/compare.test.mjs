// Every comparison rule must be shown to catch the difference it claims to,
// and every normalisation rule to hide only what it claims to. Run with
//   node --test rust-launcher/tests/parity/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import {
  parseHierarchy, flatten, compareTrees, parsePrefs, comparePrefs, makeNormaliser,
  compareRuns, applyAllowList, loadAllowList, compareExports, compareImports, RULES,
} from './compare.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const SCREEN = readFileSync(join(here, 'fixtures/screen.xml'), 'utf8');
const PREFS = readFileSync(join(here, 'fixtures/prefs.txt'), 'utf8');
const A = { pkg: 'com.parem.launcher.perfref', label: 'Parem Debug' };
const B = { pkg: 'com.parem.launcher.rust', label: 'Parem Rust' };
const T0 = '1797329100000';

/** Replace text that must be present, so a mutation can never silently miss. */
function edit(text, from, to, all = false) {
  assert.ok(text.includes(from), `fixture lacks ${JSON.stringify(from)}`);
  return all ? text.split(from).join(to) : text.replace(from, to);
}

/** The same screen as the B app would report it: other package and label. */
const asB = (xml) => edit(edit(xml, A.pkg, B.pkg, true), '"Parem Debug"', '"Parem Rust"', true);

function treeDiffs(xa, xb, na = A, nb = B) {
  const ta = parseHierarchy(xa), tb = parseHierarchy(xb);
  return compareTrees(
    { rotation: ta.rotation, nodes: flatten(ta.root, makeNormaliser(na)) },
    { rotation: tb.rotation, nodes: flatten(tb.root, makeNormaliser(nb)) });
}

const prefsDiffs = (pa, pb, ta = T0, tb = T0) =>
  comparePrefs(parsePrefs(pa), parsePrefs(pb), ta, tb, makeNormaliser(A), makeNormaliser(B));

function expectOne(diffs, kind, fragment) {
  assert.equal(diffs.length, 1, `expected one difference, got ${JSON.stringify(diffs, null, 1)}`);
  assert.equal(diffs[0].kind, kind);
  if (fragment) assert.ok(diffs[0].text.includes(fragment), diffs[0].text);
}

// ------------------------------------------------------------- equal input

test('identical screens and preferences compare equal', () => {
  assert.deepEqual(treeDiffs(SCREEN, SCREEN, A, A), []);
  assert.deepEqual(comparePrefs(parsePrefs(PREFS), parsePrefs(PREFS), T0, T0, makeNormaliser(A), makeNormaliser(A)), []);
});

test('the parser reads what the fixture holds', () => {
  const { rotation, root } = parseHierarchy(SCREEN);
  assert.equal(rotation, '0');
  const nodes = flatten(root, makeNormaliser(A));
  const sw = nodes.find((n) => n.desc === 'Auto show keyboard');
  assert.equal(sw.role, 'Switch');
  assert.equal(sw.checked, 'true');
  assert.equal(sw.stateDesc, 'On');
  assert.equal(nodes.find((n) => n.text === 'Home screen').heading, 'true');
  assert.ok(nodes.find((n) => n.text === 'Clock').actions.includes('custom=Move up'));
  const prefs = parsePrefs(PREFS)['com.parem.launcher.xml'];
  assert.deepEqual(prefs.APP_NAME_1, { type: 'string', value: 'Clock & "alarms"' });
  assert.deepEqual(prefs.APP_PACKAGE_2, { type: 'string', value: '' });
  assert.deepEqual(prefs.EMPTY_SET, { type: 'set', value: [] });
  assert.equal(prefs.HIDDEN_APPS.value.length, 2);
  assert.deepEqual(prefs.TEXT_SIZE_SCALE, { type: 'float', value: '1.15' });
});

// --------------------------------------------- differences that are normalised

test('package, label, ids, container classes, nesting, list class, small bounds and clock are normalised', () => {
  let b = asB(SCREEN);
  b = edit(b, 'id/appThemeRow" class="android.widget.LinearLayout"', 'id/themeRow" class="android.widget.FrameLayout"');
  b = edit(b, 'class="androidx.recyclerview.widget.RecyclerView"', 'class="android.widget.ListView"');
  b = edit(b, '10:06', '10:07', true);
  b = edit(b, 'Tue, 15 Dec, 100%', 'Wed, 16 Dec, 100%', true);
  b = edit(b, 'bounds="[63,450][1017,520]"', 'bounds="[66,445][1020,527]"');
  // Off-screen nodes report clipped bounds that move with the scroll position.
  b = edit(b, 'bounds="[63,3100][1017,2337]"', 'bounds="[63,3300][1017,2337]"');
  // An extra plain layout around the heading changes nesting only.
  const plain = '<node index="0" text="" resource-id="" class="android.view.ViewGroup" package="com.parem.launcher.rust" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" visible="true" heading="false" screen-reader-focusable="false" important="false" state-description="" pane-title="" hint="" tooltip="" error="" actions="select|clear-selection|a11y-focus|std:ACTION_SHOW_ON_SCREEN" bounds="[0,440][1080,530]">';
  b = edit(b, '<node index="1" text="Home screen"', `${plain}<node index="1" text="Home screen"`);
  b = edit(b, 'bounds="[66,445][1020,527]"></node>', 'bounds="[66,445][1020,527]"></node></node>');
  assert.deepEqual(treeDiffs(SCREEN, b), []);
});

test('own package and label are replaced only where they are whole', () => {
  // "Parem Debug Tools" is not the label, and a longer package is not ours.
  let a = edit(SCREEN, 'text="Parem Debug"', 'text="Parem Debug Tools"');
  let b = edit(asB(SCREEN), 'text="Parem Rust"', 'text="Parem Rust Tools"');
  assert.deepEqual(treeDiffs(a, b).map((d) => d.text), ['only in A: "Parem Debug Tools" [TextView]', 'only in B: "Parem Rust Tools" [TextView]']);
  a = edit(SCREEN, 'Open com.parem.launcher.perfref settings', 'Open com.parem.launcher.perfref2 settings');
  b = asB(SCREEN);
  assert.equal(treeDiffs(a, b).filter((d) => d.kind === 'node').length, 2);
});

test('the clock rule leaves durations and counts alone', () => {
  const b = edit(asB(SCREEN), 'Tue, 15 Dec, 100%', 'Tue, 15 Dec, 99%', true);
  assert.ok(treeDiffs(SCREEN, b).length > 0);
  const n = makeNormaliser(A);
  assert.equal(n.text('Remaining: 24:59'), 'Remaining: <time>');
  assert.equal(n.text('12m'), '12m');
  assert.equal(n.text('2h 5m'), '2h 5m');
  assert.equal(n.text('= 4'), '= 4');
  assert.equal(n.text('9:41 PM'), '<time>');
});

test('stored own package, timestamps at the same offset, and file order are normalised', () => {
  const b = edit(edit(PREFS, A.pkg, B.pkg), '1797330617728', '1797330647728');
  assert.deepEqual(prefsDiffs(PREFS, b, T0, String(Number(T0) + 20000)), []);
});

// ---------------------------------------------------- differences detected

const DETECT = [
  ['changed text', 'text="Home screen"', 'text="Home"', 'node'],
  ['changed content description', 'content-desc="Theme mode"', 'content-desc="Theme"', 'node'],
  ['role: switch shown as check box', 'class="android.widget.Switch"', 'class="android.widget.CheckBox"', 'node'],
  ['role: row announced as a button', 'resource-id="com.parem.launcher.rust:id/appThemeRow" class="android.widget.LinearLayout"', 'resource-id="com.parem.launcher.rust:id/appThemeRow" class="android.widget.Button"', 'node'],
  ['checked state', 'checkable="true" checked="true"', 'checkable="true" checked="false"', 'state', 'checked true → false'],
  ['enabled state', 'clickable="true" enabled="false"', 'clickable="true" enabled="true"', 'state', 'enabled false → true'],
  ['focusability', 'content-desc="Theme mode" checkable="false" checked="false" clickable="true" enabled="true" focusable="true"', 'content-desc="Theme mode" checkable="false" checked="false" clickable="true" enabled="true" focusable="false"', 'state', 'focusable true → false'],
  ['input focus', 'focusable="true" focused="true"', 'focusable="true" focused="false"', 'state', 'focused true → false'],
  ['heading', 'heading="true"', 'heading="false"', 'state', 'heading true → false'],
  ['state description', 'state-description="Dark"', 'state-description="Light"', 'a11y', 'stateDesc'],
  ['hint', 'hint="Search apps…"', 'hint=""', 'a11y', 'hint'],
  ['visibility', 'visible="false"', 'visible="true"', 'state', 'visible false → true'],
  ['importance to screen readers', 'text="Auto show keyboard" resource-id="" class="android.widget.TextView" package="com.parem.launcher.rust" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" visible="true" heading="false" screen-reader-focusable="false" important="false"', 'text="Auto show keyboard" resource-id="" class="android.widget.TextView" package="com.parem.launcher.rust" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" visible="true" heading="false" screen-reader-focusable="false" important="true"', 'state', 'important false → true'],
  ['a missing long-press action', 'actions="focus|select|clear-selection|click|long-click|a11y-focus|std:ACTION_SHOW_ON_SCREEN" bounds="[32,700]', 'actions="focus|select|clear-selection|click|a11y-focus|std:ACTION_SHOW_ON_SCREEN" bounds="[32,700]', 'actions', '-[long-click]'],
  ['a renamed custom action', 'custom=Move up', 'custom=Move higher', 'actions', '+[custom=Move higher]'],
  ['bounds beyond tolerance', 'bounds="[32,700][1048,840]"', 'bounds="[32,700][1048,860]"', 'bounds'],
  ['display rotation', '<hierarchy rotation="0">', '<hierarchy rotation="1">', 'rotation'],
];

for (const [name, from, to, kind, fragment] of DETECT) {
  test(`detects ${name}`, () => {
    const b = edit(asB(SCREEN), from, to);
    const diffs = treeDiffs(SCREEN, b);
    if (kind === 'node') {
      // A changed key shows as one node gone and one node added.
      assert.ok(diffs.length >= 1 && diffs.every((d) => d.kind === 'node'), JSON.stringify(diffs));
      assert.ok(diffs.some((d) => d.text.startsWith('only in A')) && diffs.some((d) => d.text.startsWith('only in B')), JSON.stringify(diffs));
    } else {
      expectOne(diffs, kind, fragment);
    }
  });
}

test('detects texts out of order', () => {
  // Swap the two list rows: same texts, different reading order.
  const clock = '<node index="0" text="Clock"';
  const b = asB(SCREEN);
  const start = b.indexOf(clock);
  const mid = b.indexOf('<node index="1" text="Parem Rust"');
  const end = b.indexOf('<node index="2" text="Open');
  const swapped = b.slice(0, start) + b.slice(mid, end) + b.slice(start, mid) + b.slice(end);
  const diffs = treeDiffs(SCREEN, swapped);
  assert.ok(diffs.some((d) => d.kind === 'node'), JSON.stringify(diffs));
});

test('detects an added and a removed node', () => {
  const privacy = SCREEN.slice(SCREEN.indexOf('<node index="6" text="Privacy"'), SCREEN.indexOf('</node></hierarchy>'));
  const removed = edit(asB(SCREEN), privacy.replaceAll(A.pkg, B.pkg), '');
  expectOne(treeDiffs(SCREEN, removed), 'node', 'only in A: "Privacy"');
  expectOne(treeDiffs(removed.replaceAll(B.pkg, A.pkg).replaceAll('"Parem Rust"', '"Parem Debug"'), asB(SCREEN)), 'node', 'only in B: "Privacy"');
});

test('a node that only has a custom action is not dropped as a container', () => {
  const plainWithAction = edit(SCREEN, 'resource-id="com.parem.launcher.perfref:id/dateTimeLayout" class="android.widget.LinearLayout" package="com.parem.launcher.perfref" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" visible="true" heading="false" screen-reader-focusable="false" important="false" state-description="" pane-title="" hint="" tooltip="" error="" actions="select|clear-selection|a11y-focus|std:ACTION_SHOW_ON_SCREEN"',
    'resource-id="com.parem.launcher.perfref:id/dateTimeLayout" class="android.widget.LinearLayout" package="com.parem.launcher.perfref" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" visible="true" heading="false" screen-reader-focusable="false" important="false" state-description="" pane-title="" hint="" tooltip="" error="" actions="select|clear-selection|a11y-focus|custom=All apps|std:ACTION_SHOW_ON_SCREEN"');
  assert.ok(treeDiffs(plainWithAction, asB(SCREEN)).some((d) => d.kind === 'node'));
});

// --------------------------------------------------- preferences detected

const PREF_DETECT = [
  ['a missing key', '    <int name="SEARCH_HINT_OPENS" value="5" />\n', '', 'SEARCH_HINT_OPENS only in A'],
  ['an extra key', '<map>\n', '<map>\n    <boolean name="NEW_KEY" value="true" />\n', 'NEW_KEY only in B'],
  ['a type change', '<int name="SEARCH_HINT_OPENS" value="5" />', '<long name="SEARCH_HINT_OPENS" value="5" />', 'type int → long'],
  ['a boolean value', '<boolean name="FIRST_OPEN" value="false" />', '<boolean name="FIRST_OPEN" value="true" />', 'FIRST_OPEN: false → true'],
  ['a float value', 'value="1.15"', 'value="1.1"', 'TEXT_SIZE_SCALE'],
  ['a string value', 'Clock &amp; &quot;alarms&quot;', 'Clock &amp; alarms', 'APP_NAME_1'],
  ['an empty string stored as missing', '    <string name="APP_PACKAGE_2"></string>\n', '', 'APP_PACKAGE_2 only in A'],
  ['a set member', 'com.android.chrome|UserHandle{0}', 'com.android.chrome', 'HIDDEN_APPS'],
  ['a timestamp at another offset', '1797330617728', '1797330917728', 'FOCUS_MODE_END_TIME'],
  ['a whole file', '== com.parem.launcher.omnibox_history.xml', '== com.parem.launcher.history.xml', 'file com.parem.launcher'],
  ['a key in a second file', '<string name="OMNIBOX_HISTORY">[]</string>', '<string name="OMNIBOX_HISTORY">["a"]</string>', 'omnibox_history.xml:OMNIBOX_HISTORY'],
];

for (const [name, from, to, fragment] of PREF_DETECT) {
  test(`detects ${name} in preferences`, () => {
    const diffs = prefsDiffs(PREFS, edit(PREFS, from, to));
    assert.ok(diffs.length >= 1, 'no difference found');
    assert.ok(diffs.every((d) => d.kind === 'prefs'));
    assert.ok(diffs.some((d) => d.text.includes(fragment)), JSON.stringify(diffs));
  });
}

test('a small number in a time-named key is compared exactly', () => {
  const a = edit(PREFS, '<int name="SEARCH_HINT_OPENS" value="5" />', '<long name="SNOOZE_UNTIL" value="3" />');
  const b = edit(PREFS, '<int name="SEARCH_HINT_OPENS" value="5" />', '<long name="SNOOZE_UNTIL" value="4" />');
  assert.ok(prefsDiffs(a, b).some((d) => d.text.includes('SNOOZE_UNTIL')));
});

test('exports: own package normalised, values and JSON types compared', () => {
  const ea = JSON.stringify({ APP_NAME_1: 'Clock', HOME_APPS_NUM: 4, GESTURE: `V:${A.pkg}:x` });
  assert.deepEqual(compareExports(ea, JSON.stringify({ APP_NAME_1: 'Clock', HOME_APPS_NUM: 4, GESTURE: `V:${B.pkg}:x` }), makeNormaliser(A), makeNormaliser(B)), []);
  const typed = compareExports(ea, JSON.stringify({ APP_NAME_1: 'Clock', HOME_APPS_NUM: '4', GESTURE: `V:${B.pkg}:x` }), makeNormaliser(A), makeNormaliser(B));
  expectOne(typed, 'export', 'HOME_APPS_NUM');
  expectOne(compareExports(ea, JSON.stringify({ APP_NAME_1: 'Clock', GESTURE: `V:${B.pkg}:x` }), makeNormaliser(A), makeNormaliser(B)), 'export', 'only in A');
});

// ---------------------------------------------------------- whole runs

function writeRun(root, { pkg, label }, steps, result = 'ok') {
  writeFileSync(join(root, 'device.txt'), `pkg=${pkg}\nlabel=${label}\nsdk=36\nabi=x86_64\nsize=1080 2400\ndensity=420\n`);
  const dir = join(root, 'scenario');
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'result.txt'), `${result}\n`);
  for (const [name, s] of Object.entries(steps)) {
    writeFileSync(join(dir, `${name}.xml`), s.xml);
    writeFileSync(join(dir, `${name}.prefs.txt`), s.prefs);
    writeFileSync(join(dir, `${name}.meta.txt`), `foreground=${s.fg ?? `${pkg}/com.parem.launcher.MainActivity`}\nime=${s.ime ?? 'false'}\ntime_ms=${T0}\npkg=${pkg}\n`);
    writeFileSync(join(dir, `${name}.incidents.txt`), s.incidents ?? '');
  }
}

function runPair(stepsA, stepsB, resultB = 'ok', resultA = 'ok') {
  const root = mkdtempSync(join(tmpdir(), 'parity-'));
  try {
    mkdirSync(join(root, 'a')); mkdirSync(join(root, 'b'));
    writeRun(join(root, 'a'), A, stepsA, resultA);
    writeRun(join(root, 'b'), B, stepsB, resultB);
    return compareRuns(join(root, 'a'), join(root, 'b'));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

const stepA = { xml: SCREEN, prefs: PREFS };
const stepB = { xml: asB(SCREEN), prefs: edit(PREFS, A.pkg, B.pkg) };

test('whole runs: equal runs give nothing', () => {
  assert.deepEqual(runPair({ '01-home': stepA }, { '01-home': stepB }), []);
});

test('whole runs: foreground, keyboard, crash, result and a missing step are differences', () => {
  expectOne(runPair({ '01-x': stepA }, { '01-x': { ...stepB, fg: 'com.android.settings/.Settings' } }), 'foreground');
  expectOne(runPair({ '01-x': stepA }, { '01-x': { ...stepB, ime: 'true' } }), 'keyboard');
  expectOne(runPair({ '01-x': stepA }, { '01-x': { ...stepB, incidents: '12-15 am_crash: [1,0,com.parem.launcher.rust,...]' } }), 'crash');
  expectOne(runPair({ '01-x': stepA }, { '01-x': stepB }, 'failed after step 1-x'), 'result');
  expectOne(runPair({ '01-x': stepA, '02-y': stepA }, { '01-x': stepB }), 'step', 'only in A');
});

test('whole runs: matching failures, absent captures and missing metadata are not parity', () => {
  const failed = 'failed after step 1-x';
  expectOne(runPair({ '01-x': stepA }, { '01-x': stepB }, failed, failed), 'result');
  expectOne(runPair({}, {}), 'capture');
  assert.ok(runPair({ '01-x': stepA }, { '01-x': { ...stepB, fg: '' } }).some(d => d.kind === 'capture'));
});

test('whole runs: a foreign app in front compares only which app it is', () => {
  const fg = 'com.android.settings/.Settings';
  assert.deepEqual(runPair({ '01-x': { ...stepA, fg } }, { '01-x': { ...stepB, fg, xml: SCREEN.replace('Home screen', 'Other') } }), []);
});

test('whole runs: a sheet owned by another window owner is a difference', () => {
  const sheet = edit(asB(SCREEN), `package="${B.pkg}" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" visible="true" heading="false" screen-reader-focusable="false" important="true"`,
    'package="android" content-desc="" checkable="false" checked="false" clickable="false" enabled="true" focusable="false" focused="false" scrollable="false" long-clickable="false" password="false" selected="false" visible="true" heading="false" screen-reader-focusable="false" important="true"');
  expectOne(runPair({ '01-x': stepA }, { '01-x': { ...stepB, xml: sheet } }), 'window');
});

test('whole runs: the same step at another number is still compared', () => {
  const diffs = runPair({ '01-a': stepA, '02-b': stepA }, { '01-a': stepB, '02-extra': stepB, '03-b': { ...stepB, ime: 'true' } });
  assert.equal(diffs.length, 2, JSON.stringify(diffs));
  assert.ok(diffs.some((d) => d.kind === 'step' && d.step === 'extra'));
  assert.ok(diffs.some((d) => d.kind === 'keyboard' && d.step === 'b'));
});

test('transfer: the other app importing this export is compared with this app importing it', () => {
  const root = mkdtempSync(join(tmpdir(), 'parity-transfer-'));
  try {
    const put = (scenario, pkg, prefs) => {
      const d = join(root, scenario);
      mkdirSync(d, { recursive: true });
      writeFileSync(join(d, 'result.txt'), 'ok\n');
      writeFileSync(join(d, '05-imported.incidents.txt'), '');
      writeFileSync(join(d, '05-imported.prefs.txt'), prefs);
      writeFileSync(join(d, '05-imported.meta.txt'), `foreground=${pkg}/x\ntime_ms=${T0}\npkg=${pkg}\n`);
    };
    put('transfer-self', A.pkg, PREFS);
    put('transfer-cross', B.pkg, edit(PREFS, A.pkg, B.pkg));
    assert.deepEqual(compareImports(root), []);
    writeFileSync(join(root, 'transfer-cross', '05-imported.incidents.txt'), 'am_crash');
    expectOne(compareImports(root), 'crash');
    put('transfer-cross', B.pkg, edit(PREFS, A.pkg, B.pkg));
    writeFileSync(join(root, 'transfer-cross', 'result.txt'), 'failed after step 5-imported\n');
    expectOne(compareImports(root), 'result');
    put('transfer-cross', B.pkg, edit(edit(PREFS, A.pkg, B.pkg), 'value="1.15"', 'value="1.0"'));
    expectOne(compareImports(root), 'prefs', 'by the other app: TEXT_SIZE_SCALE');
    rmSync(join(root, 'transfer-cross', '05-imported.prefs.txt'));
    rmSync(join(root, 'transfer-cross', '05-imported.meta.txt'));
    expectOne(compareImports(root), 'step', 'only by this app');
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

// ------------------------------------------------------------ allow-list

test('allow-list: an entry needs a reason and only matches what it names', () => {
  const root = mkdtempSync(join(tmpdir(), 'parity-allow-'));
  try {
    const file = join(root, 'allow.json');
    writeFileSync(file, JSON.stringify([{ kind: 'keyboard', match: 'shown' }]));
    assert.throws(() => loadAllowList(file), /no reason/);
    writeFileSync(file, JSON.stringify([{ scenario: 'scenario', kind: 'keyboard', match: 'shown', reason: 'test' }, { match: 'never', reason: 'stale' }]));
    const list = loadAllowList(file);
    const diffs = runPair({ '01-x': stepA }, { '01-x': { ...stepB, ime: 'true', fg: 'com.android.settings/.Settings' } });
    const { results, unused } = applyAllowList(diffs, list);
    assert.equal(results.filter((r) => r.allowed).length, 1);
    assert.equal(results.filter((r) => !r.allowed)[0].kind, 'foreground');
    assert.deepEqual(unused, [{ match: 'never', reason: 'stale' }]);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('the command exits 1 on a difference, 0 when equal, 2 on bad input', () => {
  const root = mkdtempSync(join(tmpdir(), 'parity-cli-'));
  try {
    for (const d of ['a', 'b', 'c']) mkdirSync(join(root, d));
    writeRun(join(root, 'a'), A, { '01-x': stepA });
    writeRun(join(root, 'b'), B, { '01-x': stepB });
    writeRun(join(root, 'c'), B, { '01-x': { ...stepB, ime: 'true' } });
    const run = (...args) => spawnSync(process.execPath, [join(here, 'compare.mjs'), ...args], { encoding: 'utf8' });
    assert.equal(run(join(root, 'a'), join(root, 'b')).status, 0);
    const diff = run(join(root, 'a'), join(root, 'c'));
    assert.equal(diff.status, 1);
    assert.match(diff.stdout, /DIFF {4}\[keyboard\]/);
    for (const r of RULES) assert.ok(diff.stdout.includes(r.reason), `report lacks rule ${r.id}`);
    assert.equal(run(join(root, 'a')).status, 2);
    assert.equal(run(join(root, 'a'), join(root, 'nothing')).status, 2);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
