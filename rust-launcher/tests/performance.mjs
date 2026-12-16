#!/usr/bin/env node
// Host-side comparison on a seeded disposable emulator. See performance.md.
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { isAbsolute, join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { median, parseAmStart, parseGfxinfo } from '../../scripts/perf-budget.mjs';

const A = 'com.parem.launcher.perfref', B = 'com.parem.launcher.rust';
const component = pkg => pkg + '/com.parem.launcher.MainActivity';
const KEY_SETTLE_MS = 2200;
const HOME = '-a android.intent.action.MAIN -c android.intent.category.HOME';
const RESOLVE = 'cmd package resolve-activity --brief ' + HOME;
const USAGE = 'node tests/performance.mjs --serial emulator-5554 --disposable-emulator --out NEW_DIR [--phase launch|interaction|all] [--quick]';

function check(value, message) {
  if (!value) throw new Error(message);
}

export function options(args) {
  const { values, tokens } = parseArgs({ args, tokens: true, options: {
    serial: { type: 'string' }, out: { type: 'string' }, phase: { type: 'string', default: 'all' },
    'disposable-emulator': { type: 'boolean' }, quick: { type: 'boolean', default: false },
  } });
  const { serial, out, phase, quick } = values;
  check(new Set(tokens.map(t => t.name)).size === tokens.length && values['disposable-emulator'] &&
    /^emulator-[1-9]\d{0,4}$/.test(serial) && Number(serial.slice(9)) <= 65535 &&
    out?.trim() && ['launch', 'interaction', 'all'].includes(phase), USAGE);
  return { serial, out: resolve(out), phase, quick };
}

export function distribution(values) {
  if (!values.length) return null;
  const ordered = values.toSorted((a, b) => a - b);
  const round = x => Math.round(x * 1000) / 1000;
  return { count: values.length, median: round(median(values)), mean: round(values.reduce((a, b) => a + b) / values.length),
    p95: round(ordered[Math.ceil(ordered.length * 0.95) - 1]), max: round(ordered.at(-1)) };
}

export function installed(pkg, dump) {
  const flags = [...dump.matchAll(/^\s*(?:pkgFlags|flags)=\[([^\]\n]+)\]/gm)].map(m => m[1]);
  check(dump.includes('Package [' + pkg + ']') && dump.includes('com.parem.launcher.MainActivity') &&
    flags.some(s => /\bHAS_CODE\b/.test(s)) && !flags.some(s => /\bDEBUGGABLE\b/.test(s)),
  'Expected a non-debuggable launcher fixture ' + pkg);
  return { edition: dump.includes('android.permission.POST_NOTIFICATIONS') ? 'full' : 'play',
    version: dump.match(/^\s*versionCode=(\d+)/m)?.[1] };
}

export function priorHome(text) {
  const original = text.trim().split('\n').at(-1);
  check([component(A), component(B)].includes(original) ||
    /^com\.android\.launcher3\/(?:com\.android\.launcher3)?\.(?:Launcher|uioverrides\.QuickstepLauncher)$/.test(original),
  'Choose Launcher3 or one benchmark fixture as the original Home before the test.');
  return original;
}

export function launch(text, pkg, expected) {
  const { status, launchState, totalTimeMs } = parseAmStart(text);
  const activity = text.match(/^Activity:\s*(\S+)/m)?.[1];
  check(status === 'ok' && activity === component(pkg), 'Unexpected Home activity or status ' + activity + ' ' + status);
  if (expected) check(launchState === expected && Number.isFinite(totalTimeMs) && totalTimeMs >= 0,
    'Expected ' + expected + ' launch with a time, got ' + launchState + ' ' + totalTimeMs);
  return totalTimeMs;
}

export function inputTime(event, key) {
  const swipe = key === 'swipe';
  const ns = Number(event.match(/\beventTime=(\d+),/)?.[1]);
  check(event.includes(swipe ? 'MotionEvent(' : 'KeyEvent(') &&
    event.includes(swipe ? 'action=UP,' : 'action=DOWN,') && Number.isSafeInteger(ns) && ns > 0,
  'Missing input timestamp for ' + key);
  if (!swipe) {
    const code = event.match(/\bkeyCode=(?:A?KEYCODE_)?(\w+)/)?.[1];
    check(code === key.toUpperCase() || Number(code) === (key === 'DEL' ? 67 : key.charCodeAt(0) - 97 + 29),
      'Unexpected injected key ' + code + ' for ' + key);
  }
  return ns;
}

// Input timestamps and frame starts use the device's monotonic clock. The
// window ends at the next injected event, even when completion runs late.
export function frames(gfx, events) {
  const parts = gfx.split('---PROFILEDATA---');
  check(parts.length === 3 && events.length, 'Expected one active graphics window and at least one input.');
  const [header, ...lines] = parts[1].trim().split('\n');
  const indices = ['Flags', 'IntendedVsync', 'InputEventId', 'HandleInputStart', 'FrameCompleted']
    .map(name => header.split(',').indexOf(name));
  check(indices.every(i => i >= 0), 'Unsupported framestats header.');
  // dumpsys can itself take hundreds of milliseconds. Exclude redraws
  // starting after the key observation window, even on a slow host.
  const last = events.at(-1);
  const cutoff = last.key === 'swipe' ? Infinity : last.ns + KEY_SETTLE_MS * 1e6;
  const rows = lines.map(line => {
    const cells = line.split(',');
    const [flags, intended, id, start, end] = indices.map(i => Number(cells[i]));
    check([flags, intended, id, start].every(Number.isSafeInteger), 'Invalid frame row.');
    return { flags, intended, id, start, end };
  }).filter(f => f.start >= events[0].ns && f.start < cutoff).sort((a, b) => a.start - b.start);
  const complete = rows.filter(f => Number.isSafeInteger(f.end) && f.end >= f.start);
  const used = new Set();
  const inputs = events.map(({ ns, key }, i) => {
    const until = events[i + 1]?.ns ?? Infinity;
    check(ns < until, 'Repeated or out-of-order input clock at ' + key);
    const group = complete.filter(f => f.start >= ns && f.start < until);
    const tagged = group.filter(f => !f.flags && f.id !== 0);
    // A fragment transaction can draw in a later frame without the gesture's
    // input ID. Use the same next-frame proxy for every swipe on both sides
    // and retain the independent, stricter tagged time wherever available.
    const swipe = key === 'swipe';
    const first = swipe ? group.find(f => !f.flags) : tagged[0];
    check(first, 'No completed input frame for event ' + (i + 1) + ' (' + key + ')');
    if (tagged.length) {
      check(!used.has(tagged[0].id), 'Duplicate frame input ID ' + tagged[0].id);
      used.add(tagged[0].id);
    }
    const result = { key, ns, id: first.id, delayMs: (first.end - ns) / 1e6,
      extraInputFrames: Math.max(0, tagged.length - 1), nonInputFrames: group.filter(f => !f.id).length };
    if (swipe) result.taggedMs = tagged.length ? (tagged[0].end - ns) / 1e6 : null;
    return result;
  });
  return { inputs, completed: complete.length, incomplete: rows.length - complete.length,
    nonInput: complete.filter(f => !f.id).length, over100ms: complete.filter(f => f.end - f.intended > 1e8).length,
    afterLastInput: inputs.at(-1).nonInputFrames, gfx: parseGfxinfo(gfx) };
}

export function screen(xml, pkg) {
  check(xml.includes('</hierarchy>'), 'Incomplete hierarchy.');
  const nodes = [...xml.matchAll(/<node\b([^>]*)>/g)]
    .map(m => Object.fromEntries([...m[1].matchAll(/([\w-]+)="([^"]*)"/g)].map(a => [a[1], a[2]])))
    .filter(n => n.package === pkg && n.enabled === 'true');
  const edit = nodes.find(n => n.class === 'android.widget.EditText' || n['resource-id']?.endsWith(':id/search_src_text'));
  if (!edit) {
    check(nodes.some(n => [n.text, n['content-desc']].some(value => ['Long press to select app', 'Add shortcut'].includes(value))),
      'Expected seeded English Home with an empty slot for ' + pkg);
    return null;
  }
  const rect = edit.bounds?.match(/^\[(\d+),(\d+)\]\[(\d+),(\d+)\]$/)?.slice(1).map(Number);
  check(rect && rect[0] < rect[2] && rect[1] < rect[3], 'Expected a visible drawer search field.');
  return { text: edit.text, focused: edit.focused === 'true',
    x: Math.floor((rect[0] + rect[2]) / 2), y: Math.floor((rect[1] + rect[3]) / 2) };
}

function inspect(shell, pkg) {
  const details = installed(pkg, shell('dumpsys package ' + pkg));
  const path = shell('pm path --user 0 ' + pkg).match(/^package:(\/data\/app\/[\w.+~=/\-]+\/base\.apk)$/)?.[1];
  check(path, 'Expected one installed base APK for ' + pkg);
  const sha256 = shell('sha256sum ' + path).match(/^([a-f0-9]{64})\s/)?.[1];
  check(sha256, 'Cannot identify installed APK for ' + pkg);
  return { ...details, sha256 };
}

function guard(serial, adb, shell) {
  check(adb('get-serialno') === serial &&
    (shell('getprop ro.kernel.qemu') === '1' || shell('getprop ro.boot.qemu') === '1') &&
    shell('getprop sys.boot_completed') === '1', 'A booted Android emulator with the selected serial is required.');
  check(/^Users:\s*UserInfo\{0:[^}\n]*\}\s+running$/.test(shell('pm list users')) &&
    shell('am get-current-user') === '0', 'Use an emulator with just the owner user.');
  const original = priorHome(shell(RESOLVE));
  const packages = { [A]: inspect(shell, A), [B]: inspect(shell, B) };
  check(packages[A].edition === packages[B].edition, 'Use matching Full or Play editions.');
  const size = shell('wm size').match(/^Physical size: (\d+x\d+)(?:\nOverride size: (\d+x\d+))?$/);
  check(size, 'Unknown emulator display size.');
  return { original, packages, size: size[2] ?? size[1], density: shell('wm density'),
    sdk: shell('getprop ro.build.version.sdk'), abi: shell('getprop ro.product.cpu.abi'),
    ime: shell('settings get secure show_ime_with_hard_keyboard'),
    animations: shell('settings get global animator_duration_scale') };
}

export function summarize(blocks) {
  const summary = {};
  for (const pkg of [A, B]) {
    const own = blocks.filter(b => b.pkg === pkg);
    const metrics = {};
    if (own[0].cold) {
      metrics.coldMs = distribution(own.flatMap(b => b.cold));
      metrics.hotMs = distribution(own.flatMap(b => b.hot));
    }
    if (own[0].swipes) {
      metrics.homePssKiB = distribution(own.map(b => b.homePss));
      metrics.drawerPssKiB = distribution(own.map(b => b.drawerPss));
      const swipes = own.flatMap(b => b.swipes.map(s => s.inputs[0]));
      metrics.swipeNextFrameMs = distribution(swipes.map(f => f.delayMs));
      const tagged = swipes.map(f => f.taggedMs).filter(Number.isFinite);
      metrics.swipeUntagged = swipes.length - tagged.length;
      metrics.swipeTaggedMs = tagged.length ? distribution(tagged) : null;
      const typing = own.flatMap(b => [b.type, b.erase]);
      metrics.keyMs = distribution(typing.flatMap(t => t.inputs.map(f => f.delayMs)));
      metrics.typingFrames = typing.reduce((n, t) => n + t.completed, 0);
      metrics.typingNonInput = typing.reduce((n, t) => n + t.nonInput, 0);
      metrics.typingOver100ms = typing.reduce((n, t) => n + t.over100ms, 0);
      metrics.setTailFrames = distribution(own.map(b => b.probe.afterLastInput));
      metrics.deleteTailFrames = distribution(own.map(b => b.erase.afterLastInput));
    }
    summary[pkg] = metrics;
  }
  return summary;
}

// Device transport is injected for host tests. The only possible packages
// to force-stop or assign as a new Home are the two fixed fixtures.
export async function benchmark(args, invoke, emit, wait = sleep, interrupted = () => false) {
  const { serial, phase, quick } = options(args);
  const adb = (...parts) => invoke(['-s', serial, ...parts]).replaceAll('\r', '').trim();
  const raw = command => adb('shell', command);
  const shell = command => {
    check(!interrupted(), 'Benchmark interrupted.');
    return raw(command);
  };
  const meta = { serial, phase, quick, ...guard(serial, adb, shell) };
  emit('environment', meta);
  const [width, height] = meta.size.split('x').map(Number);
  const x = Math.floor(width / 2);
  const swipe = ['input swipe', x, Math.floor(height * 0.75), x, Math.floor(height * 0.25), 200].join(' ');
  const action = 'am start -W ' + HOME;
  const blocks = [];
  let label;
  let touchedHome = false;
  const capture = (name, command) => {
    const output = shell(command);
    emit(label + '-' + name, output);
    return output;
  };
  function setHome(entry, run) {
    check(run('cmd package set-home-activity ' + entry) === 'Success' &&
      priorHome(run(RESOLVE)) === entry, 'Failed to select Home ' + entry);
  }
  function settings(name) {
    // A standard-mode Settings activity otherwise accumulates more than
    // a hundred copies during the full run and Android aborts the task.
    const output = capture(name + '-settings', 'am start -W --activity-clear-top --activity-single-top -a android.settings.SETTINGS');
    check(parseAmStart(output).status === 'ok' && /^Activity: com\.android\.settings\//m.test(output),
      'Failed to open Android Settings before ' + name);
  }
  function hierarchy(pkg, name) {
    const tmp = '/data/local/tmp/parem-perf-' + randomUUID() + '.xml';
    return screen(capture(name + '-tree', 'uiautomator dump ' + tmp + ' >/dev/null && cat ' + tmp + '; rm -f ' + tmp), pkg);
  }
  function pss(pkg, name) {
    const samples = [];
    for (let i = 0; i < 4; i++) {
      const meminfo = capture(name + '-pss-' + i, 'dumpsys meminfo ' + pkg);
      const kib = Number(meminfo.match(/TOTAL PSS:\s*(\d+)/)?.[1]);
      check(kib > 0, 'No PSS reported for ' + pkg);
      if (i) samples.push(kib);
    }
    return median(samples);
  }
  async function trace(pkg, name, keys) {
    shell('dumpsys gfxinfo ' + pkg + ' reset');
    const events = [];
    for (const key of keys) {
      const input = key === 'swipe' ? swipe : key === 'DEL' ? 'input keyevent KEYCODE_DEL' : 'input text ' + key;
      const event = key === 'swipe' ? 'MotionEvent.*action=UP,' : 'KeyEvent.*action=DOWN,';
      const text = capture(name + '-event-' + events.length,
        input + " && dumpsys input | grep '" + event + "' | tail -1");
      events.push({ ns: inputTime(text, key), key });
      if (events.length < keys.length) await wait(220);
    }
    await wait(keys[0] === 'swipe' ? 700 : KEY_SETTLE_MS);
    const gfx = capture(name + '-gfx', 'dumpsys gfxinfo ' + pkg + ' framestats');
    check(gfx.includes('[' + pkg + ']'), 'Wrong graphics process for ' + pkg);
    return frames(gfx, events);
  }
  async function interactions(b) {
    const pkg = b.pkg;
    b.homePss = pss(pkg, 'home');
    b.swipes = [];
    let field;
    for (let i = 0; i <= (quick ? 1 : 5); i++) {
      const name = 'drawer-' + i;
      if (i) {
        launch(capture(name + '-home', action), pkg);
        await wait(700);
        check(!hierarchy(pkg, name + '-before'), 'Expected Home before ' + name);
      }
      const result = await trace(pkg, name, ['swipe']);
      if (i) b.swipes.push(result);
      field = hierarchy(pkg, name);
      check(field, 'Drawer did not open after ' + name);
    }
    b.drawerPss = pss(pkg, 'drawer');
    shell('input tap ' + field.x + ' ' + field.y);
    await wait(650);
    const verify = (name, expected) => {
      const current = hierarchy(pkg, name);
      check(current?.focused && current.text === expected, 'Unexpected drawer focus or text after ' + name);
    };
    verify('focus', field.text);
    const ime = capture('ime', 'dumpsys input_method | grep mInputShown= | head -1');
    b.imeShown = ime.match(/mInputShown=(true|false)/)?.[1] ?? 'unknown';
    b.probe = await trace(pkg, 'probe', [...'set']);
    verify('probe', 'set');
    shell('input keyevent KEYCODE_DEL KEYCODE_DEL KEYCODE_DEL');
    await wait(KEY_SETTLE_MS);
    verify('reset', field.text);
    b.type = await trace(pkg, 'type', [...'settings']);
    verify('type', 'settings');
    b.erase = await trace(pkg, 'delete', Array(8).fill('DEL'));
    verify('delete', field.text);
  }

  try {
    for (const pkg of quick ? [A, B] : [A, B, B, A, B, A, A, B]) {
      label = 'block-' + (blocks.length + 1);
      const b = { pkg, block: blocks.length + 1 };
      emit(label + '-start', pkg);
      settings('begin');
      touchedHome = true;
      setHome(component(pkg), shell);
      shell('am force-stop ' + (pkg === A ? B : A));
      const measure = phase !== 'interaction';
      // Restart both processes even at the ABBA midpoint. Exclude one
      // warm-up of each transition and the first drawer opening per block.
      const cold = [], hot = [];
      for (let i = 0; i <= (measure ? (quick ? 1 : 5) : 0); i++) {
        const name = 'cold-' + i;
        if (i) settings(name);
        shell('am force-stop ' + pkg);
        await wait(1000);
        const ms = launch(capture(name, action + ' -n ' + component(pkg)), pkg, 'COLD');
        if (i) cold.push(ms);
      }
      if (measure) {
        for (let i = 0; i <= (quick ? 1 : 15); i++) {
          const name = 'hot-' + i;
          settings(name);
          await wait(1000);
          const ms = launch(capture(name, action), pkg, 'HOT');
          if (i) hot.push(ms);
        }
        Object.assign(b, { cold, hot });
      }
      await wait(2000);
      check(!hierarchy(pkg, 'home'), 'Expected Home before measuring the drawer.');
      if (phase !== 'launch') await interactions(b);
      blocks.push(b);
      emit(label, b);
    }
  } finally {
    if (touchedHome) {
      setHome(meta.original, raw);
      emit('restored', meta.original);
    }
  }
  return { meta, blocks, summary: summarize(blocks) };
}

async function main(args) {
  const { out } = options(args);
  const adb = process.env.ADB || 'adb';
  check(adb === 'adb' || isAbsolute(adb), 'ADB must be an absolute executable path.');
  mkdirSync(out, { mode: 0o700 });
  const invoke = argv => execFileSync(adb, argv, { encoding: 'utf8', timeout: 45_000, maxBuffer: 16_000_000 });
  const emit = (name, data) => {
    const time = new Date().toISOString();
    appendFileSync(join(out, 'evidence.ndjson'), JSON.stringify({ time, name, data }) + '\n');
    if (name.endsWith('-start') || name === 'restored') console.log(time, name, data);
  };
  let stopped = false;
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => { stopped = true; });
  const result = await benchmark(args, invoke, emit, sleep, () => stopped);
  writeFileSync(join(out, 'result.json'), JSON.stringify(result, null, 2) + '\n', { flag: 'wx' });
  console.log(JSON.stringify(result.summary, null, 2));
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  main(process.argv.slice(2)).catch(error => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
