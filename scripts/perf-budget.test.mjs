// Parsing and gate logic of perf-budget.mjs; the adb side needs a device.
// Run: node --test scripts/perf-budget.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { drawerScrollGesture, compare, enoughFrames, hasScreen, interleavedTimings, measurementProblems, median, overBudget, parseAmStart, parseGfxinfo, searchTarget } from './perf-budget.mjs';

test('parses am start -W output', () => {
  const out = 'Starting: Intent { act=android.intent.action.MAIN }\nStatus: ok\nLaunchState: COLD\n'
    + 'Activity: com.parem.launcher.debug/com.parem.launcher.MainActivity\nTotalTime: 412\nWaitTime: 420\nComplete\n';
  assert.deepEqual(parseAmStart(out), { status: 'ok', launchState: 'COLD', totalTimeMs: 412 });
  assert.equal(parseAmStart('Warning: Activity not started\nStatus: ok\nComplete\n').totalTimeMs, null);
});

test('parses the gfxinfo package summary', () => {
  const out = `Applications Graphics Acceleration Info:
Uptime: 1 Realtime: 1

** Graphics info for pid 123 [com.parem.launcher.debug] **

Stats since: 1ns
Total frames rendered: 240
Janky frames: 6 (2.50%)
Janky frames (legacy): 30 (12.50%)
50th percentile: 7ms
90th percentile: 12ms
95th percentile: 16ms
99th percentile: 38ms
HISTOGRAM: 5ms=100 6ms=80 38ms=5 150ms=1 200ms=0 4950ms=0
50th gpu percentile: 1ms
GPU HISTOGRAM: 1ms=200 4950ms=3
`;
  assert.deepEqual(parseGfxinfo(out), { frames: 240, jankyPct: 2.5, p50Ms: 7, p99Ms: 38, maxFrameMs: 150 });
  assert.deepEqual(parseGfxinfo('nothing'), { frames: null, jankyPct: null, p50Ms: null, p99Ms: null, maxFrameMs: null });
});

test('median handles odd, even and empty', () => {
  assert.equal(median([3, 1, 2]), 2);
  assert.equal(median([4, 1, 2, 3]), 2.5);
  assert.equal(median([]), null);
});

const run = (cold, home, jank, p99) => ({
  coldStartMs: cold,
  returnHomeMs: home,
  drawerScroll: { jankyPct: jank, p99Ms: p99, maxFrameMs: 40 },
  omniboxTyping: { jankyPct: jank, p99Ms: p99, maxFrameMs: 20 },
});

test('gate fails only past 20% and the absolute floor', () => {
  const base = run(500, 100, 20, 30);
  assert.deepEqual(compare(base, run(600, 120, 24, 300)), []);
  assert.deepEqual(compare(base, run(601, 100, 20, 30)), ['coldStartMs: 601 vs baseline 500 (+20%)']);
  // +50% but only 3 points of jank: under the floor
  assert.deepEqual(compare(run(500, 100, 6, 30), run(500, 100, 9, 30)), []);
  assert.equal(compare(run(500, 100, 6, 30), run(500, 100, 12, 30)).length, 2);
});

test('gate fails on a missing measurement or baseline', () => {
  const base = run(500, 100, 5, 30);
  assert.deepEqual(compare(base, { ...base, returnHomeMs: null }), ['returnHomeMs: not measured']);
  assert.equal(compare({}, base).length, 4);
});

test('budgets are reported per metric', () => {
  assert.deepEqual(overBudget(run(250, 90, 0.5, 20)), ['drawerScroll.maxFrameMs: 40 > 32']);
});

test('a phase with too few frames counts as not measured', () => {
  const few = { frames: 12, jankyPct: 50, p50Ms: 16, p99Ms: 105, maxFrameMs: 105 };
  assert.deepEqual(enoughFrames(few), { frames: 12, jankyPct: null, p50Ms: 16, p99Ms: null, maxFrameMs: null });
  assert.deepEqual(enoughFrames({ ...few, frames: 30 }), { ...few, frames: 30 });
});


test('screen guard requires the requested resource inside the measured package', () => {
  const node = '<node package="com.parem.launcher.debug" resource-id="com.parem.launcher:id/search_src_text" />';
  assert.equal(hasScreen(node, 'com.parem.launcher.debug', 'search_src_text'), true);
  assert.equal(hasScreen(node, 'com.parem.launcher.debug', 'homeAppsLayout'), false);
  assert.equal(hasScreen(node.replace('com.parem.launcher.debug', 'com.android.systemui'),
    'com.parem.launcher.debug', 'search_src_text'), false);
  assert.equal(hasScreen('<node package="com.parem.launcher.debug" /><node resource-id="com.parem.launcher:id/search_src_text" />',
    'com.parem.launcher.debug', 'search_src_text'), false);
});

const rustHome = '<node package="app" class="android.widget.LinearLayout" long-clickable="true" clickable="false" />';
const field = '<node package="app" class="android.widget.EditText" content-desc="Apps suchen…" focused="true" bounds="[10,120][810,240]" />';
const rustDrawer = (rows = '') => field + '<node package="app" class="android.widget.ListView" long-clickable="true" bounds="[0,500][1080,1500]">'
  + rows + '</node>';

test('Rust Home and drawer checks stay inside one package and exclude pickers', () => {
  assert.ok(hasScreen(rustHome, 'app', 'homeAppsLayout'));
  assert.ok(!hasScreen(rustHome, 'other', 'homeAppsLayout'));
  assert.ok(!hasScreen(rustHome.replace('clickable="false"', 'clickable="true"'), 'app', 'homeAppsLayout'));
  assert.ok(!hasScreen(rustDrawer(), 'app', 'homeAppsLayout'));
  assert.ok(hasScreen(rustDrawer(), 'app', 'search_src_text'));
  for (const other of [field, rustDrawer().replace('long-clickable="true"', 'long-clickable="false"'),
    rustDrawer().replace('package="app"', 'package="outside"'), rustDrawer().replace('focused="true"', 'enabled="false"'),
    '<node package="app" class="android.widget.TextView" text="Select app" />' + rustDrawer()]) {
    assert.ok(!hasScreen(other, 'app', 'search_src_text'));
  }
});

test('typing targets the real drawer input and rechecks focus in the measured app', () => {
  const kotlin = '<node package="app" resource-id="foo:id/search_src_text" focused="true" bounds="[10,120][810,240]" />';
  const foreign = kotlin.replace('package="app"', 'package="outside"').replace('[10,120]', '[0,0]');
  for (const xml of [kotlin, rustDrawer()]) {
    assert.deepEqual(searchTarget(foreign + xml, 'app'), { x: 410, y: 180, focused: true });
    assert.equal(searchTarget(foreign + xml.replace('focused="true"', 'focused="false"'), 'app').focused, false);
    assert.throws(() => searchTarget(xml.replace('[810,240]', '[810,120]'), 'app'), /bounds/);
  }
});

test('Rust scroll gestures use the outer row in plain and icon layouts', () => {
  const plain = '<node package="app" class="android.widget.TextView" text="Clock" bounds="[0,500][1080,660]" />';
  const icon = '<node package="app" class="android.widget.LinearLayout" content-desc="Clock" bounds="[0,500][1080,660]">'
    + plain.replace('[1080,660]', '[1080,600]') + '</node>';
  const hint = '<node package="app" class="android.widget.TextView" text="Hint" bounds="[0,240][890,500]" />';
  for (const row of [plain, icon]) {
    const xml = rustDrawer(row).replace(field, field + hint);
    assert.deepEqual(drawerScrollGesture(xml, 'app', 'Clock', true, 2400),
      { firstLabel: 'Clock', x: 540, from: 1440, to: 720 });
    assert.deepEqual(drawerScrollGesture(xml, 'app', 'Agenda', true, 2400),
      { firstLabel: 'Clock', x: 540, from: 720, to: 800 });
  }
  assert.throws(() => drawerScrollGesture(rustDrawer() + plain, 'app', null, false, 2400), /no measurable/);
});

test('invalid screen or insufficient frames cannot become a valid measurement', () => {
  const valid = { coldStartMs: 500, returnHomeMs: 100, drawerScroll: { frames: 30 }, omniboxTyping: { frames: 31 } };
  assert.deepEqual(measurementProblems(valid), []);
  assert.deepEqual(measurementProblems({ ...valid, coldStartMs: null, returnHomeMs: NaN }),
    ['coldStartMs: missing or invalid timing', 'returnHomeMs: missing or invalid timing']);
  assert.deepEqual(measurementProblems({ ...valid, drawerScroll: { error: 'expected drawer' } }),
    ['drawerScroll: expected drawer']);
  assert.deepEqual(measurementProblems({ ...valid, omniboxTyping: { frames: 1 } }),
    ['omniboxTyping: only 1 frames (need 30)']);
  // Invalid frame phases must not conceal independently measured start regressions.
  assert.ok(compare(run(500, 100, 5, 30), { coldStartMs: 1000, returnHomeMs: 200 })
    .some((problem) => problem.startsWith('coldStartMs: 1000')));
});

test('drawer reverse drags cannot pull past the first row', () => {
  const xml = (label) => `<node package="test.app" resource-id="test.app:id/recyclerView" bounds="[0,500][1080,1500]" />
    <node package="test.app" resource-id="test.app:id/appTitle" text="${label}" bounds="[0,500][1080,660]" />`;
  const top = drawerScrollGesture(xml('Calendar'), 'test.app', 'Calendar', true, 2400);
  assert.ok(top.to < top.from, 'turn upward when the first row is visible');
  const middle = drawerScrollGesture(xml('Drive'), 'test.app', 'Calendar', true, 2400);
  assert.equal(middle.to - middle.from, 80, 'reverse only half a visible row');
  assert.ok(middle.from > 500 && middle.to < 1500);
  assert.throws(() => drawerScrollGesture(xml('Drive'), 'other.app', 'Calendar', true, 2400));
});

// A device whose start times encode where they were taken: block * 1000 + run
// for cold start, block * 1000 + 100 + run for return home; run 0 is the warm-up.
// `warm` lists `${block}:${run}` cold starts that come back WARM.
function fakeDevice(warm = []) {
  const calls = [];
  let home;
  let block = 0;
  let cold = 0;
  let back = 0;
  return {
    calls,
    makeHome(pkg) {
      home = pkg;
      block += 1;
      cold = back = 0;
      calls.push(`home ${pkg}`);
    },
    stop(pkg) {
      calls.push(`stop ${pkg}`);
    },
    coldStart(pkg) {
      calls.push(`cold ${pkg}`);
      const run = cold++;
      return { launchState: warm.includes(`${block}:${run}`) ? 'WARM' : 'COLD', totalTimeMs: block * 1000 + run };
    },
    returnHome() {
      calls.push(`return ${home}`);
      return { status: 'ok', totalTimeMs: block * 1000 + 100 + back++ };
    },
  };
}

test('start timings run in ABBA blocks, each making its package Home and then stopping the other', (t) => {
  t.mock.method(console, 'log', () => {});
  const device = fakeDevice();
  interleavedTimings('ref', 'cand', device);
  // one warm-up plus five kept cold starts and fifteen kept returns, measured on the block's own Home
  const other = (pkg) => (pkg === 'ref' ? 'cand' : 'ref');
  const block = (pkg) => [`home ${pkg}`, `stop ${other(pkg)}`, ...Array(6).fill(`cold ${pkg}`), ...Array(16).fill(`return ${pkg}`)];
  assert.deepEqual(device.calls, [...block('ref'), ...block('cand'), ...block('cand'), ...block('ref')]);
});

test('each side keeps five cold starts and fifteen returns per block, drops every warm-up and pools its two blocks', (t) => {
  t.mock.method(console, 'log', () => {});
  const { reference, candidate } = interleavedTimings('ref', 'cand', fakeDevice());
  const kept = (from, runs = 5) => Array.from({ length: runs }, (_, i) => from + i + 1);
  assert.deepEqual(reference.timingBlocks, [
    { block: 1, coldStartMs: kept(1000), returnHomeMs: kept(1100, 15) },
    { block: 4, coldStartMs: kept(4000), returnHomeMs: kept(4100, 15) },
  ]);
  assert.deepEqual(candidate.timingBlocks, [
    { block: 2, coldStartMs: kept(2000), returnHomeMs: kept(2100, 15) },
    { block: 3, coldStartMs: kept(3000), returnHomeMs: kept(3100, 15) },
  ]);
  assert.equal(reference.coldStartMs, median([...kept(1000), ...kept(4000)]));
  assert.equal(reference.returnHomeMs, median([...kept(1100, 15), ...kept(4100, 15)]));
  assert.equal(candidate.coldStartMs, median([...kept(2000), ...kept(3000)]));
  assert.equal(candidate.returnHomeMs, median([...kept(2100, 15), ...kept(3100, 15)]));
});

test('a side needs half of its ten runs accepted for a median, as before', (t) => {
  t.mock.method(console, 'log', () => {});
  // A warm warm-up is discarded anyway; block 2 losing all five leaves exactly half.
  const half = interleavedTimings('ref', 'cand', fakeDevice(['2:0', '2:1', '2:2', '2:3', '2:4', '2:5']));
  assert.deepEqual(half.candidate.timingBlocks[0].coldStartMs, []);
  assert.equal(half.candidate.coldStartMs, median([3001, 3002, 3003, 3004, 3005]));
  const less = interleavedTimings('ref', 'cand', fakeDevice(['2:1', '2:2', '2:3', '2:4', '2:5', '3:1']));
  assert.equal(less.candidate.coldStartMs, null);
  assert.notEqual(less.candidate.returnHomeMs, null);
  assert.equal(less.reference.coldStartMs, median([1001, 1002, 1003, 1004, 1005, 4001, 4002, 4003, 4004, 4005]));
});
