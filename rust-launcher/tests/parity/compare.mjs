#!/usr/bin/env node
// Compare two capture folders written by capture.sh, one per app, and print
// every difference per scenario and step. Exit 1 if any difference is not on
// the allow-list, 2 on bad input.
//
//   node compare.mjs A_DIR B_DIR [--allow allow-list.json]
//
// What is compared, per step: the foreground app and keyboard, any crash or
// ANR, the accessibility tree (visible texts in order, content descriptions,
// roles, checked/enabled/selected/focus state, heading, state description,
// the action list, bounds) and every stored preference by key, type and
// value. What is normalised, and why, is RULES below: each rule is a place a
// real difference could hide, so keep the list short and every entry argued.
import { readFileSync, readdirSync, existsSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export const RULES = [
  { id: 'package', reason: 'Each build has its own applicationId (perfref, debug, rust); the app\'s own package name is replaced by $PKG in texts, foreground and stored values.' },
  { id: 'label', reason: 'Each build has its own launcher label ("Parem Debug" or the Rust test label); it is replaced by $LABEL. Only the exact whole label is replaced.' },
  { id: 'resource-id', reason: 'View ids are not visible to users or screen readers and differ between the two apps by design; they are not compared.' },
  { id: 'containers', reason: 'Nodes that carry no text, description, state or action (plain layouts) are skipped: the Rust app builds its own view tree, and nesting is not something a user or screen reader perceives. Any node with something to read or do is compared.' },
  { id: 'container-class', reason: 'Class names of plain layouts (FrameLayout, LinearLayout, RelativeLayout, View, ViewGroup, androidx layouts) all read as no role; they compare as "container". Every other class is compared as the role it announces.' },
  { id: 'list-class', reason: 'RecyclerView, ListView and GridView all announce as a list; they compare as "list".' },
  { id: 'bounds', reason: `Bounds are compared within ${8} px (3 dp at 420 dpi) per edge: text measurement and rounding differ by a pixel or two between view trees. Off-screen nodes report clipped bounds and are compared only by their visible flag.` },
  { id: 'clock', reason: 'Times of day and running countdowns (10:06, 9:41 PM, Remaining: 24:59) and weekday dates (Tue, 15 Dec) change while a run lasts; they become <time> and <date>. Durations like 12m and counts are not touched.' },
  { id: 'timestamps', reason: 'Stored epoch times (keys ending in _TIME, _TIMESTAMP, _MS, _UPDATED, _FETCHED, _UNTIL) differ by when each run happened; they compare as minutes from the moment the step was captured, within 1 minute. Type and key are still compared.' },
  { id: 'foreign-screens', reason: 'When another app or the system is in front (Settings, the role dialog, the dialer), only which app and activity is in front is compared: that screen is not ours.' },
];

const BOUNDS_TOLERANCE = 8;
const PLAIN = new Set([
  'android.widget.FrameLayout', 'android.widget.LinearLayout', 'android.widget.RelativeLayout',
  'android.view.View', 'android.view.ViewGroup', 'android.widget.AbsoluteLayout',
  'androidx.constraintlayout.widget.ConstraintLayout', 'androidx.coordinatorlayout.widget.CoordinatorLayout',
  'androidx.cardview.widget.CardView', 'android.widget.TableLayout', 'android.widget.TableRow',
]);
const LISTS = new Set([
  'androidx.recyclerview.widget.RecyclerView', 'android.widget.ListView', 'android.widget.GridView',
]);
const TIME_KEY = /(_TIME|_TIMESTAMP|_MS|_UPDATED|_FETCHED|_UNTIL)$/;

// ------------------------------------------------------------------ parsing

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
export function unescape(s) {
  return s.replace(/&(#x[0-9a-f]+|#[0-9]+|[a-z]+);/gi, (m, e) => {
    if (e[0] === '#') return String.fromCodePoint(e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10));
    return ENTITIES[e] ?? m;
  });
}

function attrs(tag) {
  const out = {};
  for (const m of tag.matchAll(/([\w:-]+)="([^"]*)"/g)) out[m[1]] = unescape(m[2]);
  return out;
}

/** Parse a hierarchy dump into { rotation, root } with node.children. */
export function parseHierarchy(xml) {
  const tokens = xml.matchAll(/<(\/?)(hierarchy|node)\b([^>]*?)(\/?)>/g);
  let rotation = null, root = null;
  const stack = [];
  for (const [, close, name, body, selfClose] of tokens) {
    if (name === 'hierarchy') {
      if (!close) rotation = attrs(body).rotation ?? null;
      continue;
    }
    if (close) { stack.pop(); continue; }
    const node = { ...attrs(body), children: [] };
    if (stack.length) stack[stack.length - 1].children.push(node); else if (!root) root = node;
    if (!selfClose) stack.push(node);
  }
  if (!root) throw new Error('no node in hierarchy');
  return { rotation, root };
}

/** Parse read_prefs output: "== file" headers, each followed by a <map>. */
export function parsePrefs(text) {
  const files = {};
  const parts = text.split(/^== (.+)$/m);
  for (let i = 1; i < parts.length; i += 2) files[parts[i].trim()] = parseMap(parts[i + 1]);
  return files;
}

function parseMap(xml) {
  const map = {};
  const body = xml.replace(/<\?xml[^>]*\?>/, '');
  const re = /<(string|int|long|float|boolean|set)\s+name="([^"]*)"\s*(?:value="([^"]*)")?\s*(\/>|>([\s\S]*?)<\/\1>)/g;
  for (const m of body.matchAll(re)) {
    const [, type, rawName, value, , inner] = m;
    const name = unescape(rawName);
    if (type === 'set') {
      const items = [...(inner ?? '').matchAll(/<string>([\s\S]*?)<\/string>|<string\s*\/>/g)].map((s) => unescape(s[1] ?? ''));
      map[name] = { type, value: items.sort() };
    } else if (type === 'string') {
      map[name] = { type, value: unescape(inner ?? '') };
    } else {
      map[name] = { type, value: value ?? '' };
    }
  }
  return map;
}

function readKeyValues(file) {
  const out = {};
  if (!existsSync(file)) return out;
  for (const line of readFileSync(file, 'utf8').split('\n')) {
    const i = line.indexOf('=');
    if (i > 0) out[line.slice(0, i)] = line.slice(i + 1);
  }
  return out;
}

// ------------------------------------------------------------ normalising

export function makeNormaliser({ pkg, label }) {
  const escaped = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const pkgRe = pkg ? new RegExp(`${escaped(pkg)}(?![\\w])`, 'g') : null;
  return {
    text(s) {
      if (!s) return s ?? '';
      let out = s;
      if (label && out === label) out = '$LABEL';
      if (pkgRe) out = out.replace(pkgRe, '$PKG');
      // Clock rule: 24 h and 12 h times, then "Tue, 15 Dec" or "Dec 15" dates.
      out = out.replace(/\b\d{1,2}:[0-5]\d(\s?[AP]M)?\b/g, '<time>');
      out = out.replace(/\b(Mon|Tue|Wed|Thu|Fri|Sat|Sun)[a-z]*,?\s+(\d{1,2}\s+[A-Z][a-z]{2,8}|[A-Z][a-z]{2,8}\s+\d{1,2})\b/g, '<date>');
      return out;
    },
    pkg(s) { return pkgRe && s ? s.replace(pkgRe, '$PKG') : s ?? ''; },
  };
}

function role(cls) {
  if (!cls || PLAIN.has(cls)) return 'container';
  if (LISTS.has(cls)) return 'list';
  return cls.replace(/^android\.(widget|view)\./, '');
}

const STATE_KEYS = ['checkable', 'checked', 'enabled', 'clickable', 'long-clickable', 'focusable', 'focused',
  'scrollable', 'selected', 'password', 'visible', 'heading', 'screen-reader-focusable', 'important'];

/**
 * Flatten the tree in reading order to the nodes a user or screen reader can
 * perceive, each reduced to the attributes that are compared.
 */
export function flatten(root, norm) {
  const out = [];
  const walk = (n) => {
    const r = role(n.class);
    const actions = (n.actions ?? '').split('|').filter(Boolean).map((a) => norm.text(a)).sort();
    const significant = n.text || n['content-desc'] || r !== 'container' || n['state-description'] ||
      n['pane-title'] || n.hint || n.error || n.tooltip ||
      ['checkable', 'clickable', 'long-clickable', 'scrollable', 'heading'].some((k) => n[k] === 'true') ||
      actions.some((a) => a.startsWith('custom'));
    if (significant) {
      const node = {
        text: norm.text(n.text), desc: norm.text(n['content-desc']), role: r,
        stateDesc: norm.text(n['state-description']), paneTitle: norm.text(n['pane-title']),
        hint: norm.text(n.hint), error: norm.text(n.error), tooltip: norm.text(n.tooltip),
        actions, bounds: parseBounds(n.bounds),
      };
      for (const k of STATE_KEYS) node[k] = n[k] ?? '';
      out.push(node);
    }
    for (const c of n.children) walk(c);
  };
  walk(root);
  return out;
}

function parseBounds(b) {
  const m = /\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]/.exec(b ?? '');
  return m ? m.slice(1).map(Number) : null;
}

const describe = (n) => {
  const name = n.text || n.desc || n.stateDesc || n.hint || '(no text)';
  return `${JSON.stringify(name)} [${n.role}]`;
};

// ------------------------------------------------------------- comparing

/** Longest common subsequence alignment on a key; returns pairs and leftovers. */
function align(a, b, key) {
  const ka = a.map(key), kb = b.map(key);
  const n = a.length, m = b.length;
  const dp = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) {
    dp[i][j] = ka[i] === kb[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
  }
  const ops = [];
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (ka[i] === kb[j]) { ops.push(['same', a[i], b[j]]); i++; j++; }
    else if (dp[i + 1][j] >= dp[i][j + 1]) ops.push(['onlyA', a[i++]]);
    else ops.push(['onlyB', b[j++]]);
  }
  while (i < n) ops.push(['onlyA', a[i++]]);
  while (j < m) ops.push(['onlyB', b[j++]]);
  return ops;
}

export function compareTrees(a, b) {
  const diffs = [];
  if (a.rotation !== b.rotation) diffs.push({ kind: 'rotation', text: `display rotation ${a.rotation} → ${b.rotation}` });
  // Texts and descriptions in reading order. Role is part of the key: the
  // same words as a button and as plain text are different things to a user.
  const key = (n) => `${n.role}\u0000${n.text}\u0000${n.desc}`;
  for (const [op, x, y] of align(a.nodes, b.nodes, key)) {
    if (op === 'onlyA') diffs.push({ kind: 'node', text: `only in A: ${describe(x)}` });
    else if (op === 'onlyB') diffs.push({ kind: 'node', text: `only in B: ${describe(x)}` });
    else diffs.push(...compareNode(x, y));
  }
  return diffs;
}

function compareNode(x, y) {
  const diffs = [];
  const at = describe(x);
  for (const k of STATE_KEYS) {
    if (x[k] !== y[k]) diffs.push({ kind: 'state', text: `${at}: ${k} ${x[k]} → ${y[k]}` });
  }
  for (const k of ['stateDesc', 'paneTitle', 'hint', 'error', 'tooltip']) {
    if (x[k] !== y[k]) diffs.push({ kind: 'a11y', text: `${at}: ${k} ${JSON.stringify(x[k])} → ${JSON.stringify(y[k])}` });
  }
  const onlyA = x.actions.filter((v) => !y.actions.includes(v));
  const onlyB = y.actions.filter((v) => !x.actions.includes(v));
  if (onlyA.length || onlyB.length) {
    diffs.push({ kind: 'actions', text: `${at}: actions ${onlyA.length ? `-[${onlyA.join(', ')}]` : ''}${onlyB.length ? ` +[${onlyB.join(', ')}]` : ''}`.replace(': actions  ', ': actions ') });
  }
  // Off-screen nodes report clipped, often inverted, bounds.
  if (x.visible === 'true' && y.visible === 'true' && x.bounds && y.bounds &&
      x.bounds.some((v, i) => Math.abs(v - y.bounds[i]) > BOUNDS_TOLERANCE)) {
    diffs.push({ kind: 'bounds', text: `${at}: bounds [${x.bounds}] → [${y.bounds}]` });
  }
  return diffs;
}

export function comparePrefs(a, b, timeA, timeB, normA, normB) {
  const diffs = [];
  const files = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const file of [...files].sort()) {
    const fa = a[file], fb = b[file];
    if (!fa || !fb) { diffs.push({ kind: 'prefs', text: `file ${file} only in ${fa ? 'A' : 'B'}` }); continue; }
    const keys = new Set([...Object.keys(fa), ...Object.keys(fb)]);
    for (const k of [...keys].sort()) {
      const va = fa[k], vb = fb[k];
      const where = file === 'com.parem.launcher.xml' ? k : `${file}:${k}`;
      if (!va || !vb) { diffs.push({ kind: 'prefs', text: `${where} only in ${va ? 'A' : 'B'} (${show(va ?? vb)})` }); continue; }
      if (va.type !== vb.type) { diffs.push({ kind: 'prefs', text: `${where}: type ${va.type} → ${vb.type} (${show(va)} → ${show(vb)})` }); continue; }
      let xa = value(va, normA), xb = value(vb, normB);
      if (va.type === 'long' && TIME_KEY.test(k) && timeA && timeB) {
        const ma = minutesFrom(va.value, timeA), mb = minutesFrom(vb.value, timeB);
        if (ma !== null && mb !== null) { if (Math.abs(ma - mb) <= 1) continue; xa = `${ma} min from capture`; xb = `${mb} min from capture`; }
      }
      if (xa !== xb) diffs.push({ kind: 'prefs', text: `${where}: ${xa} → ${xb}` });
    }
  }
  return diffs;
}

function value(v, norm) {
  if (v.type === 'set') return JSON.stringify(v.value.map((s) => norm.pkg(s)).sort());
  return v.type === 'string' ? JSON.stringify(norm.pkg(v.value)) : v.value;
}
function show(v) { return `${v.type} ${v.type === 'set' ? JSON.stringify(v.value) : JSON.stringify(v.value)}`; }

// Epoch milliseconds only: small numbers (counts, durations, day numbers)
// are compared exactly.
function minutesFrom(raw, captured) {
  const t = Number(raw), c = Number(captured);
  if (!Number.isFinite(t) || !Number.isFinite(c) || t < 1e12) return null;
  return Math.round((t - c) / 60000);
}

function foregroundOf(meta, norm) {
  const f = meta.foreground ?? '';
  const [p, act = ''] = f.split('/');
  return `${norm.pkg(p)}/${act.startsWith('.') ? p + act : act}`;
}

export function compareStep(dirA, dirB, baseA, baseB, ctx) {
  const diffs = [];
  const metaA = readKeyValues(join(dirA, `${baseA}.meta.txt`));
  const metaB = readKeyValues(join(dirB, `${baseB}.meta.txt`));
  for (const [side, dir, base, meta] of [['A', dirA, baseA, metaA], ['B', dirB, baseB, metaB]]) {
    if (!meta.foreground || !['true', 'false'].includes(meta.ime) || !Number(meta.time_ms))
      diffs.push({ kind: 'capture', text: `${side} is missing focus, keyboard or timestamp metadata` });
    for (const suffix of ['xml', 'prefs.txt', 'incidents.txt']) {
      if (!existsSync(join(dir, `${base}.${suffix}`)))
        diffs.push({ kind: 'capture', text: `${side} is missing ${suffix}` });
    }
  }
  const fgA = foregroundOf(metaA, ctx.normA), fgB = foregroundOf(metaB, ctx.normB);
  if (metaA.density !== metaB.density) diffs.push({ kind: 'device', text: `display density ${metaA.density} → ${metaB.density}` });
  if (fgA !== fgB) diffs.push({ kind: 'foreground', text: `in front: ${fgA} → ${fgB}` });
  if ((metaA.ime ?? '') !== (metaB.ime ?? '')) diffs.push({ kind: 'keyboard', text: `keyboard shown: ${metaA.ime} → ${metaB.ime}` });
  for (const [side, dir, base] of [['A', dirA, baseA], ['B', dirB, baseB]]) {
    const file = join(dir, `${base}.incidents.txt`);
    const text = existsSync(file) ? readFileSync(file, 'utf8').trim() : '';
    if (text) diffs.push({ kind: 'crash', text: `crash or ANR in ${side}: ${text.split('\n')[0].slice(0, 300)}` });
  }
  const own = (fg) => fg.startsWith('$PKG/');
  const xmlA = join(dirA, `${baseA}.xml`), xmlB = join(dirB, `${baseB}.xml`);
  if (own(fgA) && own(fgB) && existsSync(xmlA) && existsSync(xmlB)) {
    const ta = parseHierarchy(readFileSync(xmlA, 'utf8'));
    const tb = parseHierarchy(readFileSync(xmlB, 'utf8'));
    // A sheet or dialog is its own window; whose it is matters.
    const pa = ctx.normA.pkg(ta.root.package), pb = ctx.normB.pkg(tb.root.package);
    if (pa !== pb) diffs.push({ kind: 'window', text: `window belongs to ${pa} → ${pb}` });
    diffs.push(...compareTrees(
      { rotation: ta.rotation, nodes: flatten(ta.root, ctx.normA) },
      { rotation: tb.rotation, nodes: flatten(tb.root, ctx.normB) }));
  }
  const pfA = join(dirA, `${baseA}.prefs.txt`), pfB = join(dirB, `${baseB}.prefs.txt`);
  if (existsSync(pfA) && existsSync(pfB)) {
    diffs.push(...comparePrefs(parsePrefs(readFileSync(pfA, 'utf8')), parsePrefs(readFileSync(pfB, 'utf8')),
      metaA.time_ms, metaB.time_ms, ctx.normA, ctx.normB));
  }
  return diffs;
}

export function compareExports(a, b, normA, normB) {
  let ja, jb;
  try { ja = JSON.parse(a); jb = JSON.parse(b); } catch (e) { return [{ kind: 'export', text: `export is not JSON: ${e.message}` }]; }
  const diffs = [];
  const keys = new Set([...Object.keys(ja), ...Object.keys(jb)]);
  for (const k of [...keys].sort()) {
    if (!(k in ja) || !(k in jb)) { diffs.push({ kind: 'export', text: `${k} only in ${k in ja ? 'A' : 'B'}` }); continue; }
    const va = normA.pkg(JSON.stringify(ja[k])), vb = normB.pkg(JSON.stringify(jb[k]));
    // JSON number vs string is a type difference an importer may not accept.
    if (va !== vb) diffs.push({ kind: 'export', text: `${k}: ${va} → ${vb}` });
  }
  return diffs;
}

function steps(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter((f) => /^\d+-.*\.meta\.txt$/.test(f)).map((f) => f.slice(0, -'.meta.txt'.length)).sort();
}

export function compareRuns(dirA, dirB) {
  const devA = readKeyValues(join(dirA, 'device.txt')), devB = readKeyValues(join(dirB, 'device.txt'));
  const ctx = { normA: makeNormaliser(devA), normB: makeNormaliser(devB) };
  const results = [];
  const add = (scenario, stepName, list) => { for (const d of list) results.push({ scenario, step: stepName, ...d }); };
  for (const k of ['sdk', 'abi', 'size', 'density']) {
    if (devA[k] !== devB[k]) add('(device)', '-', [{ kind: 'device', text: `${k} ${devA[k]} → ${devB[k]}: runs are not comparable` }]);
  }
  const scenarios = new Set([dirA, dirB].flatMap((d) => readdirSync(d).filter((f) => statSync(join(d, f)).isDirectory() && !f.startsWith('.'))));
  // transfer-cross imports A's file into B in run A, and B's into A in run
  // B, so it is compared within each run against transfer-self below.
  scenarios.delete('transfer-cross');
  for (const s of [...scenarios].sort()) {
    const sa = join(dirA, s), sb = join(dirB, s);
    if (!existsSync(sa) || !existsSync(sb)) { add(s, '-', [{ kind: 'scenario', text: `captured only in ${existsSync(sa) ? 'A' : 'B'}` }]); continue; }
    // Closed system dialogs and screens that never settled: shown, not counted.
    for (const [side, d] of [['A', sa], ['B', sb]]) {
      const noise = existsSync(join(d, 'noise.txt')) ? readFileSync(join(d, 'noise.txt'), 'utf8').trim() : '';
      if (noise) add(s, '-', [{ kind: 'note', text: `${side}: ${noise.split('\n').join(', ')}`, allowed: 'harness note: emulator dialog closed or a screen that kept changing; check the steps if a difference follows' }]);
    }
    const ra = readFileSync(join(sa, 'result.txt'), 'utf8').trim(), rb = readFileSync(join(sb, 'result.txt'), 'utf8').trim();
    // If both sides failed at the same selector, the path still needs checking.
    if (ra !== 'ok' || rb !== 'ok') add(s, '-', [{ kind: 'result', text: `A ${ra}; B ${rb}` }]);
    const stA = steps(sa), stB = steps(sb);
    if (!stA.length && !stB.length) add(s, '-', [{ kind: 'capture', text: 'Neither side captured a step' }]);
    for (const [op, x, y] of align(stA, stB, (n) => n.replace(/^\d+-/, ''))) {
      // Numbers differ when one app took an extra step earlier; each side
      // reads its own file.
      if (op === 'same') add(s, x.replace(/^\d+-/, ''), compareStep(sa, sb, x, y, ctx));
      else add(s, x.replace(/^\d+-/, ''), [{ kind: 'step', text: `step reached only in ${op === 'onlyA' ? 'A' : 'B'}` }]);
    }
    for (const file of ['export.json']) {
      const fa = join(sa, file), fb = join(sb, file);
      if (existsSync(fa) !== existsSync(fb)) add(s, file, [{ kind: 'export', text: `${file} only in ${existsSync(fa) ? 'A' : 'B'}` }]);
      else if (existsSync(fa)) add(s, file, compareExports(readFileSync(fa, 'utf8'), readFileSync(fb, 'utf8'), ctx.normA, ctx.normB));
    }
  }
  for (const [side, dir] of [['A', dirA], ['B', dirB]]) add(`transfer (${side}'s export)`, 'imported', compareImports(dir));
  return results;
}

/**
 * The other app must import this app's export into the same stored
 * preferences as this app itself does: transfer-self against transfer-cross.
 */
export function compareImports(dir) {
  const self = join(dir, 'transfer-self'), cross = join(dir, 'transfer-cross');
  if (!existsSync(self) && !existsSync(cross)) return [];
  if (!existsSync(self) || !existsSync(cross)) return [{ kind: 'scenario', text: `only ${existsSync(self) ? 'transfer-self' : 'transfer-cross'} was captured` }];
  const diffs = [];
  // The main comparison already checks transfer-self. The peer can still
  // crash on restart or fail to restore Home after reaching the import step.
  const result = join(cross, 'result.txt');
  if (!existsSync(result) || readFileSync(result, 'utf8').trim() !== 'ok')
    diffs.push({ kind: 'result', text: 'transfer-cross did not complete' });
  for (const step of steps(cross)) {
    const file = join(cross, `${step}.incidents.txt`);
    if (!existsSync(file)) diffs.push({ kind: 'capture', text: `transfer-cross ${step} missing incidents` });
    else if (readFileSync(file, 'utf8').trim()) diffs.push({ kind: 'crash', text: `crash or ANR in transfer-cross ${step}` });
  }
  const pick = (d) => steps(d).find((n) => n.endsWith('-imported'));
  const a = pick(self), b = pick(cross);
  if (!a || !b) return [...diffs, { kind: 'step', text: `import step reached ${a ? 'only by this app' : b ? 'only by the other app' : 'by neither app'}` }];
  const norm = (d, n) => makeNormaliser({ pkg: readKeyValues(join(d, `${n}.meta.txt`)).pkg });
  const metaA = readKeyValues(join(self, `${a}.meta.txt`)), metaB = readKeyValues(join(cross, `${b}.meta.txt`));
  return diffs.concat(comparePrefs(parsePrefs(readFileSync(join(self, `${a}.prefs.txt`), 'utf8')), parsePrefs(readFileSync(join(cross, `${b}.prefs.txt`), 'utf8')),
    metaA.time_ms, metaB.time_ms, norm(self, a), norm(cross, b)).map((d) => ({ ...d, text: `imported by itself → by the other app: ${d.text}` })));
}

// ------------------------------------------------------------ allow-list

export function loadAllowList(file) {
  const list = JSON.parse(readFileSync(file, 'utf8'));
  if (!Array.isArray(list)) throw new Error('allow-list must be an array');
  for (const [i, e] of list.entries()) {
    if (!e.reason || !String(e.reason).trim()) throw new Error(`allow-list entry ${i} has no reason`);
    if (!e.match) throw new Error(`allow-list entry ${i} has no match`);
  }
  return list;
}

export function applyAllowList(results, list) {
  const used = new Set();
  const out = results.map((r) => {
    if (r.allowed) return r;
    const i = list.findIndex((e) => (!e.scenario || e.scenario === r.scenario) && (!e.step || e.step === r.step) &&
      (!e.kind || e.kind === r.kind) && r.text.includes(e.match));
    if (i < 0) return r;
    used.add(i);
    return { ...r, allowed: list[i].reason };
  });
  return { results: out, unused: list.filter((_, i) => !used.has(i)) };
}

// ------------------------------------------------------------------ report

export function report(results, unused) {
  const lines = ['Normalisation rules (each can hide a real difference):'];
  for (const r of RULES) lines.push(`  ${r.id}: ${r.reason}`);
  lines.push('');
  let current = '';
  for (const r of results) {
    const head = `${r.scenario} / ${r.step}`;
    if (head !== current) { lines.push(head); current = head; }
    lines.push(`  ${r.allowed ? 'allowed' : 'DIFF   '} [${r.kind}] ${r.text}${r.allowed ? `  (${r.allowed})` : ''}`);
  }
  for (const e of unused) lines.push(`unused allow-list entry: ${JSON.stringify(e)}`);
  const open = results.filter((r) => !r.allowed).length;
  lines.push('', `${open} difference(s) not allowed, ${results.length - open} allowed.`);
  return { text: lines.join('\n'), open };
}

function main(argv) {
  const args = argv.slice(2);
  const allowAt = args.indexOf('--allow');
  const allowFile = allowAt >= 0 ? args.splice(allowAt, 2)[1] : null;
  if (args.length !== 2) {
    console.error('usage: node compare.mjs A_DIR B_DIR [--allow allow-list.json]');
    return 2;
  }
  const [a, b] = args;
  for (const d of [a, b]) if (!existsSync(join(d, 'device.txt'))) { console.error(`${d}: no device.txt, not a capture`); return 2; }
  const list = allowFile ? loadAllowList(allowFile) : [];
  const { results, unused } = applyAllowList(compareRuns(a, b), list);
  const { text, open } = report(results, unused);
  console.log(text);
  return open ? 1 : 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) process.exitCode = main(process.argv);
