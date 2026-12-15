#!/usr/bin/env node
// Performance baseline + regression check, run by hand: CI no longer runs it
// (see docs/RELEASE_CHECKLIST.md). Drives an attached device or emulator over
// adb: cold start and return-to-home via `am start -W`, drawer scroll and
// omnibox typing frame timing via `dumpsys gfxinfo`.
//
//   node scripts/perf-budget.mjs [--package <id>] [--out <file>] [--baseline <file>] [--write-baseline]
//
// --out also saves a screenshot of each frame-timing phase next to the file.
// measurePair and gate compare a pinned reference and the candidate,
// installed side by side.
//
// Compares against scripts/perf-baseline.json and exits 1 when a gated metric
// regresses by more than 20%. The absolute budgets (BUDGETS) are for a
// mid-range phone and are only reported: an emulator is not one.
// Expects the APK installed and the screen unlocked. A debuggable build gets
// its first-run prefs seeded through run-as; any other build must already be
// past onboarding.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync, appendFileSync, openSync, closeSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const root = resolve(import.meta.dirname, '..');
const BASELINE_FILE = resolve(root, 'scripts/perf-baseline.json');
const ACTIVITY = 'com.parem.launcher.MainActivity';
const RUNS = 10;
export const TOLERANCE = 0.2;

// Metrics the regression check gates. A regression must also exceed `floor` in
// absolute terms: a phase renders ~70-120 frames, so a few slow frames on a
// shared machine move jank by several points. p99 and the worst frame are
// reported but not gated: at this frame count they are one or two outliers
// (p99 swung 81 → 101 ms between two runs of the same commit).
export const GATED = [
  { key: 'coldStartMs', floor: 10 },
  { key: 'returnHomeMs', floor: 10 },
  { key: 'drawerScroll.jankyPct', floor: 5 },
  { key: 'omniboxTyping.jankyPct', floor: 5 },
];

export const BUDGETS = [
  { key: 'coldStartMs', max: 300 },
  { key: 'returnHomeMs', max: 100 },
  { key: 'drawerScroll.jankyPct', max: 1 },
  { key: 'drawerScroll.maxFrameMs', max: 32 },
  { key: 'omniboxTyping.jankyPct', max: 1 },
  { key: 'omniboxTyping.maxFrameMs', max: 32 },
];

export function parseAmStart(text) {
  const field = (name) => text.match(new RegExp(`^\\s*${name}: (\\S+)`, 'm'))?.[1];
  const total = field('TotalTime');
  return {
    status: field('Status') ?? null,
    launchState: field('LaunchState') ?? null,
    totalTimeMs: total === undefined ? null : Number(total),
  };
}

// The package summary at the top of `dumpsys gfxinfo <pkg>`; the first
// "Janky frames:" line is the current one, "(legacy)" is the old heuristic.
export function parseGfxinfo(text) {
  const num = (re) => {
    const m = text.match(re);
    return m ? Number(m[1]) : null;
  };
  const histogram = text.match(/^\s*HISTOGRAM:(.*)$/m)?.[1] ?? '';
  let maxFrameMs = null;
  for (const [, ms, count] of histogram.matchAll(/(\d+)ms=(\d+)/g)) {
    if (Number(count) > 0) maxFrameMs = Math.max(maxFrameMs ?? 0, Number(ms));
  }
  return {
    frames: num(/^\s*Total frames rendered: (\d+)/m),
    jankyPct: num(/^\s*Janky frames: \d+ \(([\d.]+)%\)/m),
    p50Ms: num(/^\s*50th percentile: (\d+)ms/m),
    p99Ms: num(/^\s*99th percentile: (\d+)ms/m),
    maxFrameMs,
  };
}

export function median(values) {
  if (values.length === 0) return null;
  const s = [...values].sort((a, b) => a - b);
  const mid = Math.floor(s.length / 2);
  return s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2;
}

export const metric = (result, key) => key.split('.').reduce((o, k) => o?.[k], result) ?? null;

// Returns one line per problem; empty means the gate passes. A metric missing
// from the current run fails (the measurement broke); one missing from the
// baseline fails too, so the gate can't silently stop checking it.
export function compare(baseline, current, tolerance = TOLERANCE) {
  const problems = [];
  for (const { key, floor } of GATED) {
    const base = metric(baseline, key);
    const cur = metric(current, key);
    if (cur === null) problems.push(`${key}: not measured`);
    else if (base === null) problems.push(`${key}: no baseline (run with --write-baseline)`);
    else if (cur > base * (1 + tolerance) && cur - base > floor) {
      problems.push(`${key}: ${cur} vs baseline ${base} (+${Math.round((cur / base - 1) * 100)}%)`);
    }
  }
  return problems;
}

export function overBudget(current) {
  return BUDGETS.filter(({ key, max }) => {
    const v = metric(current, key);
    return v !== null && v > max;
  }).map(({ key, max }) => `${key}: ${metric(current, key)} > ${max}`);
}

export function summaryTable(baseline, current) {
  const keys = [...new Set([...GATED, ...BUDGETS].map((m) => m.key))];
  const budget = (key) => BUDGETS.find((b) => b.key === key)?.max ?? '';
  const rows = keys.map((key) =>
    `| ${key} | ${metric(current, key) ?? '—'} | ${metric(baseline, key) ?? '—'} | ${budget(key)} | ${GATED.some((g) => g.key === key) ? 'yes' : 'no'} |`);
  return ['| metric | this run | baseline | budget (mid-range) | gated |', '|---|---|---|---|---|', ...rows].join('\n');
}

// --- device side -----------------------------------------------------------

const sleepMs = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
const adb = (...args) => execFileSync('adb', ['shell', ...args], { encoding: 'utf8' });

// Kotlin exposes resource names. Rust builds the views in code, so identify
// its controls by their structure, independent of the current translation.
function appNodes(xml, pkg) {
  const nodes = [];
  let depth = 0;
  for (const [tag] of xml.matchAll(/<\/?node\b[^>]*>/g)) {
    if (tag.startsWith('</')) {
      depth--;
      continue;
    }
    const node = Object.fromEntries([...tag.matchAll(/([\w-]+)="([^"]*)"/g)].map(([, k, v]) => [k, v]));
    if (node.package === pkg) nodes.push({ ...node, depth });
    if (!tag.endsWith('/>')) depth++;
  }
  return nodes;
}

const named = (n, name) => n['resource-id']?.endsWith(':id/' + name);
const rustView = (n, type) => n?.class === 'android.widget.' + type && !n['resource-id'] && n.enabled !== 'false';
const bounds = (n) => n?.bounds?.match(/^\[(\d+),(\d+)\]\[(\d+),(\d+)\]$/)?.slice(1).map(Number);

function rustDrawer(nodes) {
  // The picker and hidden apps have a title before the field. Widget and
  // checklist searches have no long-clickable list of app rows.
  const field = nodes.find((n) => rustView(n, 'TextView') || rustView(n, 'EditText'));
  const list = nodes.find((n) => rustView(n, 'ListView') && n['long-clickable'] === 'true');
  if (list && rustView(field, 'EditText') && field['content-desc']) return { field, list };
}

function screenNode(xml, pkg, resource) {
  const nodes = appNodes(xml, pkg);
  const target = nodes.find((n) => named(n, resource));
  if (target) return target;
  if (resource === 'search_src_text') return rustDrawer(nodes)?.field;
  if (resource === 'homeAppsLayout') {
    return nodes.find((n) => rustView(n, 'LinearLayout') && n['long-clickable'] === 'true' && n.clickable === 'false');
  }
}

export function hasScreen(xml, pkg, resource) {
  return !!screenNode(xml, pkg, resource);
}

export function searchTarget(xml, pkg) {
  const field = screenNode(xml, pkg, 'search_src_text');
  const box = bounds(field);
  if (!box || box[0] >= box[2] || box[1] >= box[3]) throw new Error('search field has no bounds');
  return { x: Math.round((box[0] + box[2]) / 2), y: Math.round((box[1] + box[3]) / 2), focused: field.focused === 'true' };
}

// Pulling beyond the first row intentionally dismisses Parem's drawer. Keep
// reverse drags below one row of travel and turn upward when the first row is visible.
export function drawerScrollGesture(xml, pkg, topLabel, down, screenHeight) {
  const nodes = appNodes(xml, pkg);
  const list = nodes.find((n) => named(n, 'recyclerView')) ?? rustDrawer(nodes)?.list;
  const rows = nodes.filter((n) => named(n, 'appTitle'));
  if (rustView(list, 'ListView')) {
    // Each direct child is a plain title or an entire row with icons and usage.
    for (const n of nodes.slice(nodes.indexOf(list) + 1)) {
      if (n.depth <= list.depth) break;
      if (n.depth === list.depth + 1 && (n.text || n['content-desc'])) rows.push(n);
    }
  }
  const box = bounds(list);
  if (!box || !rows.length) throw new Error('drawer has no measurable app rows');
  const firstLabel = rows[0].text || rows[0]['content-desc'];
  const rowHeight = Math.max(...rows.map((row) => { const b = bounds(row); return b ? b[3] - b[1] : 0; }));
  const reverse = down && firstLabel !== topLabel;
  const clamp = (y) => Math.max(box[1] + 1, Math.min(box[3] - 1, Math.round(y)));
  const from = clamp(screenHeight * (reverse ? 0.3 : 0.6));
  const to = reverse ? clamp(from + rowHeight / 2) : clamp(screenHeight * 0.3);
  if (from === to) throw new Error('drawer is too short for a scroll gesture');
  return { firstLabel, x: Math.round((box[0] + box[2]) / 2), from, to };
}

export function measurementProblems(result) {
  const timings = ['coldStartMs', 'returnHomeMs']
    .filter((metric) => !Number.isFinite(result?.[metric]) || result[metric] < 0)
    .map((metric) => `${metric}: missing or invalid timing`);
  return timings.concat(['drawerScroll', 'omniboxTyping'].flatMap((phase) => {
    const value = result[phase];
    if (value?.error) return [`${phase}: ${value.error}`];
    return value?.frames >= MIN_FRAMES ? [] : [`${phase}: only ${value?.frames ?? 0} frames (need ${MIN_FRAMES})`];
  }));
}

function hierarchy() {
  adb('rm -f /data/local/tmp/parem-perf.xml');
  adb('uiautomator dump /data/local/tmp/parem-perf.xml');
  return adb('cat /data/local/tmp/parem-perf.xml');
}

function requireScreen(pkg, resource) {
  const xml = hierarchy();
  if (!hasScreen(xml, pkg, resource)) throw new Error(`expected ${pkg} ${resource}; hierarchy: ${xml}`);
  return xml;
}

function seedPrefs(pkg) {
  // Skip the role chooser and onboarding, as SmokeTest does; never overwrite
  // existing prefs. Fails harmlessly on a non-debuggable build.
  const version = readFileSync(resolve(root, 'rust-launcher/src/onboarding.rs'), 'utf8')
    .match(/^const VERSION: i32 = (\d+);/m)[1];
  const file = 'shared_prefs/com.parem.launcher.xml';
  const xml = `<?xml version=\\"1.0\\" encoding=\\"utf-8\\" standalone=\\"yes\\" ?><map>`
    + `<boolean name=\\"FIRST_OPEN\\" value=\\"false\\" />`
    + `<int name=\\"ONBOARDING_VERSION_SEEN\\" value=\\"${version}\\" />`
    + `<boolean name=\\"AUTO_LAUNCH_SINGLE_MATCH\\" value=\\"false\\" /></map>`;
  try {
    adb(`run-as ${pkg} sh -c 'mkdir -p shared_prefs && (test -f ${file} || printf %s "${xml}" > ${file})'`);
  } catch {
    console.log(`run-as failed for ${pkg}: not seeding prefs`);
  }
}

const startHome = () => parseAmStart(adb('am start -W -a android.intent.action.MAIN -c android.intent.category.HOME'));
const startSettings = () => adb('am start -W -a android.settings.SETTINGS');

function coldStart(pkg) {
  startSettings();
  adb(`am force-stop ${pkg}`);
  sleepMs(1000);
  return parseAmStart(adb(`am start -W -a android.intent.action.MAIN -c android.intent.category.HOME -n ${pkg}/${ACTIVITY}`));
}

function returnHome() {
  startSettings();
  sleepMs(1000);
  return startHome();
}

function screenSize() {
  const sizes = [...adb('wm size').matchAll(/(\d+)x(\d+)/g)];
  const [, w, h] = sizes.at(-1);
  return { w: Number(w), h: Number(h) };
}

// Fewer frames than this and one slow frame moves jank by several points:
// treat the phase as not measured rather than gate on noise.
export const MIN_FRAMES = 30;
export const enoughFrames = (f) => (f.frames !== null && f.frames >= MIN_FRAMES ? f
  : { ...f, jankyPct: null, p99Ms: null, maxFrameMs: null });

// shot: where to save a screenshot of what the phase ended on, so a run with
// too few frames can be diagnosed afterwards
function frames(pkg, open, act, shot) {
  let out;
  let stage = 'open home';
  try {
    startHome();
    sleepMs(1500);
    requireScreen(pkg, 'homeAppsLayout');
    stage = 'open drawer';
    open();
    sleepMs(1500);
    const initialScreen = requireScreen(pkg, 'search_src_text');
    if (shot) writeFileSync(shot.replace(/\.png$/, '.start.xml'), initialScreen);
    adb(`dumpsys gfxinfo ${pkg} reset`);
    stage = 'exercise drawer';
    act(initialScreen);
    sleepMs(1000);
    out = parseGfxinfo(adb(`dumpsys gfxinfo ${pkg}`));
    requireScreen(pkg, 'search_src_text');
  } catch (error) {
    out = { error: `${stage}: ${error.message}` };
  } finally {
    // Preserve the failed screen instead of silently measuring another app.
    if (shot) {
      const screenshot = openSync(shot, 'w');
      try {
        execFileSync('adb', ['exec-out', 'screencap', '-p'], { stdio: ['ignore', screenshot, 'pipe'] });
      } finally {
        closeSync(screenshot);
      }
      writeFileSync(shot.replace(/\.png$/, '.xml'), hierarchy());
      if (out?.error) writeFileSync(shot.replace(/\.png$/, '.events.txt'), adb('logcat -b events -d -t 300'));
    }
    startHome();
  }
  return out.error ? out : enoughFrames(out);
}

// The accepted times of `runs` runs, after one more that is never kept.
function samples(label, runs, fn, accept) {
  fn(); // warm-up: the first start after an install or a Home switch pays for verification and JIT
  const times = [];
  for (let i = 0; i < runs; i++) {
    const r = fn();
    if (accept(r) && r.totalTimeMs !== null) times.push(r.totalTimeMs);
    else console.log(`${label}: dropped run ${i + 1} (${JSON.stringify(r)})`);
  }
  console.log(`${label}: ${times.join(' ')} ms`);
  return times;
}

// No value unless at least half of the runs were accepted.
const acceptedMedian = (times, runs) => (times.length >= runs / 2 ? median(times) : null);
const isCold = (r) => r.launchState === 'COLD';
const isOk = (r) => r.status === 'ok';

const adbDevice = {
  makeHome(pkg) {
    seedPrefs(pkg);
    console.log(adb(`cmd package set-home-activity ${pkg}/${ACTIVITY}`).trim());
  },
  stop(pkg) {
    adb(`am force-stop ${pkg}`);
  },
  coldStart,
  returnHome,
};

// Two blocks per side, so each side still gets RUNS cold starts.
const BLOCK_RUNS = RUNS / 2;
// Single return-home samples on the former CI emulator scatter from about 0.5x to 1.8x
// their median, so 10 per side gave a false red on about 4% of runs (bootstrap
// of 120 samples from #88 and #93); 30 per side brings that under 0.5%.
const RETURN_BLOCK_RUNS = 15;

// Cold start and return home of two installed packages, in blocks run as
// reference, candidate, candidate, reference (ABBA): emulator drift over the
// run then lands on both sides alike instead of on whichever ran second. Each
// block makes its package Home and seeds its prefs first, then stops the other
// package so neither side runs with the other's process alive, and samples()
// drops one warm-up run per metric. `device` is the adb side, a parameter so
// the schedule can be tested without one.
export function interleavedTimings(reference, candidate, device) {
  const blocks = [reference, candidate, candidate, reference].map((pkg, i) => {
    device.makeHome(pkg);
    // After the Home switch: stopping the current Home first would restart it at once
    device.stop(pkg === reference ? candidate : reference);
    const label = (name) => `${name} (block ${i + 1}, ${pkg})`;
    return {
      pkg,
      block: i + 1,
      coldStartMs: samples(label('cold start'), BLOCK_RUNS, () => device.coldStart(pkg), isCold),
      returnHomeMs: samples(label('return home'), RETURN_BLOCK_RUNS, () => device.returnHome(), isOk),
    };
  });
  const side = (pkg) => {
    const own = blocks.filter((b) => b.pkg === pkg);
    return {
      coldStartMs: acceptedMedian(own.flatMap((b) => b.coldStartMs), own.length * BLOCK_RUNS),
      returnHomeMs: acceptedMedian(own.flatMap((b) => b.returnHomeMs), own.length * RETURN_BLOCK_RUNS),
      timingBlocks: own.map(({ block, coldStartMs, returnHomeMs }) => ({ block, coldStartMs, returnHomeMs })),
    };
  };
  return { reference: side(reference), candidate: side(candidate) };
}

// Drawer scroll and omnibox typing frame timing of pkg, which must be Home.
function framePhases(pkg, shotDir) {
  const { w, h } = screenSize();
  const x = Math.round(w / 2);
  const openDrawer = () => adb(`input swipe ${x} ${Math.round(h * 0.75)} ${x} ${Math.round(h * 0.25)} 200`);
  const shot = (name) => shotDir && resolve(shotDir, name);
  const drawerScroll = frames(pkg, openDrawer, (initialScreen) => {
    const topLabel = drawerScrollGesture(initialScreen, pkg, null, false, h).firstLabel;
    let xml = initialScreen;
    for (let round = 0; round < 3; round++) {
      for (const down of [false, false, true, true]) {
        const { x, from, to } = drawerScrollGesture(xml, pkg, topLabel, down, h);
        adb(`input swipe ${x} ${from} ${x} ${to} 150`);
        sleepMs(700);
        xml = requireScreen(pkg, 'search_src_text');
      }
    }
  }, shot('drawer-scroll.png'));
  // Seeded debug prefs disable auto-launch; focus the actual input explicitly.
  const omniboxTyping = frames(pkg, () => {
    openDrawer();
    sleepMs(1500);
    const xml = requireScreen(pkg, 'search_src_text');
    const target = searchTarget(xml, pkg);
    adb(`input tap ${target.x} ${target.y}`);
    if (!searchTarget(hierarchy(), pkg).focused) throw new Error('search text field is not focused');
  }, () => {
    for (let round = 0; round < 3; round++) {
      for (const c of ['%s', ...'settings']) {
        adb(`input text ${c}`);
        sleepMs(300);
      }
      for (let i = 0; i < 9; i++) {
        adb('input keyevent KEYCODE_DEL');
        sleepMs(150);
      }
    }
  }, shot('omnibox-typing.png'));
  return { drawerScroll, omniboxTyping };
}

export function measure(pkg, shotDir) {
  adbDevice.makeHome(pkg);
  const coldStartMs = acceptedMedian(samples('cold start', RUNS, () => coldStart(pkg), isCold), RUNS);
  const returnHomeMs = acceptedMedian(samples('return home', RUNS, returnHome, isOk), RUNS);
  return { package: pkg, coldStartMs, returnHomeMs, ...framePhases(pkg, shotDir) };
}

// Both packages installed: start timings interleaved, then each one's frame
// phases with it as Home, reference first.
export function measurePair(reference, candidate, referenceDir, candidateDir) {
  const timings = interleavedTimings(reference, candidate, adbDevice);
  const side = (pkg, own, dir) => {
    adbDevice.makeHome(pkg);
    adbDevice.stop(pkg === reference ? candidate : reference);
    return { package: pkg, ...own, ...framePhases(pkg, dir) };
  };
  const referenceResult = side(reference, timings.reference, referenceDir);
  return { reference: referenceResult, candidate: side(candidate, timings.candidate, candidateDir) };
}

// Prints the comparison, adds it to the GitHub step summary and returns the
// exit code: 1 on a regression or an invalid measurement on either side.
export function gate(baseline, current) {
  const invalid = measurementProblems(current);
  const table = summaryTable(baseline, current);
  const problems = [...measurementProblems(baseline).map((p) => `invalid baseline: ${p}`), ...compare(baseline, current)];
  const budget = overBudget(current);
  const report = [table, '', ...invalid.map((p) => `INVALID MEASUREMENT ${p}`), ...problems.map((p) => `REGRESSION ${p}`), ...budget.map((b) => `over budget (not gated) ${b}`)].join('\n');
  console.log(JSON.stringify(current, null, 2) + '\n\n' + report);
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `## Performance\n\n${report}\n`);
  return problems.length || invalid.length ? 1 : 0;
}

function main(argv) {
  const opt = (name) => {
    const i = argv.indexOf(name);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const pkg = opt('--package') ?? 'com.parem.launcher.debug';
  const outDir = opt('--out') && dirname(resolve(opt('--out')));
  if (outDir) mkdirSync(outDir, { recursive: true });
  const current = measure(pkg, outDir);
  const json = JSON.stringify(current, null, 2) + '\n';
  if (outDir) writeFileSync(opt('--out'), json);
  if (argv.includes('--write-baseline')) {
    const invalid = measurementProblems(current);
    if (invalid.length) {
      console.error(json + invalid.join('\n'));
      return 1;
    }
    writeFileSync(BASELINE_FILE, json);
    console.log(`wrote ${BASELINE_FILE}`);
    return 0;
  }
  let baseline = {};
  const baselineFile = opt('--baseline') ?? BASELINE_FILE;
  try {
    baseline = JSON.parse(readFileSync(baselineFile, 'utf8'));
  } catch {
    console.log(`no baseline at ${baselineFile}`);
  }
  return gate(baseline, current);
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  process.exitCode = main(process.argv.slice(2));
}
