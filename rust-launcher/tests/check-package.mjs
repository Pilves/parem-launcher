#!/usr/bin/env node
// Linux CI and local use. Requires Android build-tools 35+, unzip, zip and readelf.
// Default to all four ABIs. Bundles always use the Gradle application ID.
//   node tests/check-package.mjs play --abi x86_64 target/apk/parem-rust-debug.apk
//   node tests/check-package.mjs full --release rust-launcher-full-release-unsigned.apk
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const USAGE = 'node tests/check-package.mjs play|full|isolated [--gradle] [--abi ABI] [--release [--tag TAG]] FILE.apk|FILE.aab ...';
const MACHINES = new Map([
  ['arm64-v8a', ['ELF64', 'AArch64']],
  ['armeabi-v7a', ['ELF32', 'ARM']],
  ['x86', ['ELF32', 'Intel 80386']],
  ['x86_64', ['ELF64', 'Advanced Micro Devices X86-64']],
]);
const PKG = 'com.parem.launcher';
const PAIRING = PKG + '.helper.GrayscalePairing$Receiver';
const POST = 'android.permission.POST_NOTIFICATIONS';

function check(ok, message) {
  if (!ok) throw new Error(message);
}

export function options(args) {
  const { values, positionals: [edition, ...files] } = parseArgs({
    args, allowPositionals: true,
    options: {
      gradle: { type: 'boolean' }, abi: { type: 'string' },
      release: { type: 'boolean' }, tag: { type: 'string' },
    },
  });
  check(['play', 'full', 'isolated'].includes(edition) && files.length &&
    files.every(f => /\.(apk|aab)$/.test(f)), USAGE);
  check(values.abi === undefined || MACHINES.has(values.abi), 'Expected --abi ' + [...MACHINES.keys()].join('|'));
  check(values.tag === undefined || (values.release && /^v[0-9][0-9A-Za-z.-]*$/.test(values.tag)), 'Expected --release --tag v…');
  check(!values.release || (!values.abi && edition !== 'isolated'), 'Release checks require all ABIs and a distribution edition');
  check(edition !== 'isolated' || !(values.gradle || files.some(f => f.endsWith('.aab'))),
    'The isolated build is a standalone APK only');
  return { edition, files, gradle: values.gradle || values.release, release: values.release, tag: values.tag, abis: values.abi ? [values.abi] : [...MACHINES.keys()] };
}

export function contents(names, abis, bundle, gradle = bundle) {
  const prefix = bundle ? 'base/' : '';
  const dex = names.filter(n => n.endsWith('.dex'));
  const libs = abis.map(abi => prefix + 'lib/' + abi + '/libparem_launcher.so');
  const native = names.filter(n => n.endsWith('.so') || /^(?:base\/)?lib\/.*[^/]$/.test(n));
  check(new Set(names).size === names.length, 'Duplicate ZIP entry');
  check(native.length === libs.length && libs.every(lib => native.includes(lib)),
    'Expected only libparem_launcher.so for ' + abis.join(', ') + ', found ' + native.join(', '));
  // A debug Gradle package may place the generated resource constants in classes2.dex.
  const path = bundle ? 'base/dex/classes' : 'classes';
  check(dex.length && (gradle || dex.length === 1) &&
    dex.every((_, i) => dex.includes(path + (i ? i + 1 : '') + '.dex')),
    'Missing or unexpected DEX files: ' + dex.join(', '));
  check(!names.some(n => /\.(class|jar|kotlin_module|kotlin_builtins)$/.test(n)),
    'Unexpected JVM or Kotlin payload');
  return { dex, libs };
}

export function elf(header, abi) {
  const [bits, machine] = MACHINES.get(abi);
  const field = name => header.match(new RegExp('^\\s*' + name + ':\\s*(.+)$', 'm'))?.[1].trim();
  check(field('Class') === bits && field('Machine') === machine &&
    field('Data')?.includes('little endian') && field('Type')?.startsWith('DYN'),
    abi + ' must contain an ' + bits + ' shared object for ' + machine);
  const loads = header.split('\n').filter(line => /^\s*LOAD\s/.test(line));
  check(loads.length > 0, abi + ' has no LOAD segments');
  for (const load of loads) {
    const fields = load.trim().split(/\s+/);
    const align = BigInt(fields.at(-1));
    check(align >= 16384n && (align & (align - 1n)) === 0n && BigInt(fields[1]) % align === BigInt(fields[2]) % align,
      abi + ' LOAD alignment is incompatible with 16 KiB pages: ' + load.trim());
  }
}

// ZIP offsets change when bundletool generates split APKs. Check the native
// library settings in BundleConfig.pb to verify alignment for those APKs.
// These three nested messages use only varints and length-delimited fields.
function field(data, wanted) {
  let i = 0, result;
  function integer() {
    let n = 0;
    for (let shift = 0; shift <= 28 && i < data.length; shift += 7) {
      const byte = data[i++];
      n += (byte & 127) * 2 ** shift;
      if (!(byte & 128)) return n;
    }
    throw new Error('Malformed BundleConfig.pb varint');
  }
  while (i < data.length) {
    const tag = integer();
    check(tag >= 8 && [0, 2].includes(tag & 7), 'Invalid BundleConfig.pb field');
    const n = integer();
    let value = n;
    if ((tag & 7) === 2) {
      value = data.subarray(i, i + n);
      i += n;
    }
    check(i <= data.length, 'Truncated BundleConfig.pb');
    if ((tag >>> 3) === wanted) {
      check(result === undefined, 'Duplicate BundleConfig.pb field');
      result = value;
    }
  }
  return result;
}

export function bundleConfig(bytes) {
  const optimizations = field(bytes, 2);
  const native = Buffer.isBuffer(optimizations) && field(optimizations, 2);
  // Config.UncompressNativeLibraries: enabled = 1, alignment = 2.
  // Enum 2 requests PAGE_ALIGNMENT_16K, enum 3 requests PAGE_ALIGNMENT_64K.
  check(Buffer.isBuffer(native) && field(native, 1) === 1 && [2, 3].includes(field(native, 2)),
    'Bundle must request uncompressed native libraries and at least 16 KiB ZIP alignment');
}

// aapt2 prints the same tree for binary APK XML and the bundle's proto XML.
// Keep parents so a HOME query can never stand in for MainActivity's filter.
function xmlTree(xml) {
  const nodes = [], stack = [];
  for (const line of xml.split('\n')) {
    const element = line.match(/^( *)E: ([\w-]+)/);
    if (element) {
      const indent = element[1].length;
      while (stack.at(-1)?.indent >= indent) stack.pop();
      const node = { tag: element[2], indent, parent: stack.at(-1) };
      nodes.push(node);
      stack.push(node);
    }
    const attr = line.match(/^\s*A: (?:[^= ]+:)?(package|versionCode|versionName|name|debuggable|testOnly|extractNativeLibs|exported|resource|permission|packageNames|accessibilityEventTypes|accessibilityFlags)(?:\(0x[\da-f]+\))?=(?:"([^"]*)"|(\S+))/i);
    if (attr && stack.length) stack.at(-1)[attr[1]] = attr[2] ?? attr[3];
  }
  return nodes;
}

// Release packaging can shorten resource filenames. Follow the service's
// manifest reference and the compiled table, including proto bundle XML.
export function lockResource(xml, resources) {
  const nodes = xmlTree(xml);
  const service = nodes.find(n => n.tag === 'service' && n.name === PKG + '.helper.MyAccessibilityService');
  check(service?.permission === 'android.permission.BIND_ACCESSIBILITY_SERVICE' &&
    service.exported === 'false', 'Missing or unprotected accessibility service');
  const meta = nodes.find(n => n.tag === 'meta-data' && n.parent === service &&
    n.name === 'android.accessibilityservice');
  const config = resources.match(/^\s*resource (0x[\da-f]+) xml\/accessibility_service_config[ \t]*\r?\n\s+\(\) \(file\) (res\/(?:xml\/)?[-+\w]+\.xml) /im);
  check(config && [('@' + config[1]), '@xml/accessibility_service_config'].includes(meta?.resource),
    'Accessibility service must reference the packaged lock filter');
  return config[2];
}

export function lockFilter(xml, gradle) {
  const [service] = xmlTree(xml);
  const expected = gradle ? PKG + '.debug,' + PKG : PKG + '.rust';
  check(service?.tag === 'accessibility-service' && service.packageNames === expected,
    'Wrong lock event package filter, expected ' + expected);
  check(Number(service.accessibilityEventTypes) === 1 && Number(service.accessibilityFlags) === 1 &&
    !/canRetrieveWindowContent/.test(xml), 'Lock requires only view-click events and default flags');
}

// Match both release artifacts to the same version the owner bumps before tagging.
function releaseVersion(tag) {
  const config = readFileSync(new URL('../build.gradle', import.meta.url), 'utf8');
  const code = Number(config.match(/^\s*versionCode\s+(\d+)\s*$/m)?.[1]);
  const name = config.match(/^\s*versionName\s+"([^"]+)"\s*$/m)?.[1];
  check(Number.isSafeInteger(code) && code > 0 && name, 'Missing release version in rust-launcher/build.gradle');
  if (tag !== undefined) {
    check(code > 113 && tag === name, 'The release must update v6.3.1 (113) and match the tag ' + tag);
    for (const path of ['docs/releases/' + name + '-notes.md', 'fastlane/metadata/android/en-US/changelogs/' + code + '.txt']) {
      check(readFileSync(new URL('../../' + path, import.meta.url), 'utf8').trim(), 'Missing notes in ' + path);
    }
  }
  return { code, name };
}

export function manifest(xml, edition, gradle, release) {
  const nodes = xmlTree(xml);
  const isolated = edition === 'isolated', full = edition === 'full';
  const has = (tag, name) => nodes.some(n => n.tag === tag && n.name === name);
  const app = nodes.find(n => n.tag === 'application');
  const root = nodes.find(n => n.tag === 'manifest');
  const id = root?.package;
  if (release) {
    check(id === PKG && app?.debuggable !== 'true' && app?.testOnly !== 'true', 'Expected a production launcher');
    check(Number(root.versionCode) === release.code && root.versionName === release.name,
      'Expected ' + release.name + ' (' + release.code + '), found ' + root.versionName + ' (' + root.versionCode + ')');
  }
  const expected = PKG + (gradle ? (app?.debuggable === 'true' ? '.debug' : '') : isolated ? '.rust.isolated' : '.rust');
  check(id === expected, 'Expected application ID ' + expected + ', found ' + id);
  check(app?.extractNativeLibs === 'false', 'Native libraries must load directly from the APK');
  const main = nodes.find(n => n.tag === 'activity' && n.name === PKG + '.MainActivity');
  const category = name => nodes.some(n => n.tag === 'category' && n.name === 'android.intent.category.' + name &&
    n.parent?.tag === 'intent-filter' && n.parent.parent === main);
  check(main?.exported === 'true' && category('LAUNCHER'), 'Missing exported launcher activity');
  check(category('HOME') === !isolated, 'Incorrect Home intent filter');
  const permissions = nodes.filter(n => n.tag.startsWith('uses-permission'));
  check(permissions.some(n => n.name === POST) === full, 'Unexpected POST_NOTIFICATIONS grant configuration for ' + edition);
  check(has('receiver', PAIRING) === full && xml.includes('GrayscalePairing') === full,
    'Unexpected grayscale pairing receiver configuration for ' + edition);
  if (full) check(nodes.filter(n => n.tag === 'receiver' && n.name === PAIRING).every(n => n.exported === 'false'),
    'Pairing receiver must be private');
  if (!isolated) {
    for (const name of ['INTERNET', 'ACCESS_NETWORK_STATE', 'RECEIVE_BOOT_COMPLETED', 'SET_WALLPAPER']) {
      check(has('uses-permission', 'android.permission.' + name), 'Missing scheduled job permission ' + name);
    }
    check(has('service', PKG + '.rust.Jobs'), 'Missing launcher job service');
  }
  if (isolated) {
    check(!permissions.length && !nodes.some(n => ['service', 'receiver', 'provider', 'permission'].includes(n.tag)) &&
      !has('category', 'android.intent.category.HOME'), 'Isolated build contains permissions, services, receivers or Home');
  }
  return id;
}

// Only Android callback adapters generated by Rust and Gradle's resource
// constants belong in DEX. Check definitions, not strings referencing APIs.
const adapters = new Set([...readFileSync(new URL('../tools/src/adapters.rs', import.meta.url), 'utf8')
  .matchAll(/pub const \w+: &str =\s*"(com\/parem\/launcher\/[^"]+)";/g)].map(m => m[1]));

export function classes(dump, edition, gradle) {
  const names = [...dump.matchAll(/Class descriptor\s*:\s*'L([^;]+);'/g)].map(m => m[1]);
  const full = edition === 'full';
  check(new Set(names).size === names.length, 'Duplicate DEX class');
  for (const name of names) {
    check(adapters.has(name) || (gradle && /^com\/parem\/launcher\/R(?:\$\w+)?$/.test(name)),
      'Unexpected DEX class ' + name);
  }
  for (const required of ['ParemApp', 'MainActivity', 'rust/Listener', 'rust/Adapter', 'rust/ClockUpdates', 'rust/ClockFormat']) {
    check(names.includes('com/parem/launcher/' + required), 'Missing DEX adapter ' + required);
  }
  check(names.includes('com/parem/launcher/rust/ProfileChanges') === (edition !== 'isolated'),
    'Unexpected profile receiver for ' + edition);
  for (const name of [PAIRING.replaceAll('.', '/'), 'com/parem/launcher/rust/LocalServices']) {
    check(names.includes(name) === full, 'Unexpected pairing DEX class configuration for ' + name);
  }
  if (edition === 'isolated') {
    check(!names.some(n => /\/(FakeHomeActivity|MyAccessibilityService|DeviceAdmin|QuietNotificationListener|Jobs)$/.test(n)),
      'Isolated build contains a Home, receiver or service class');
  }
}

export function pairing(bytes, edition, abi) {
  for (const token of ['GrayscalePairing', POST, '_adb-tls-pairing._tcp', '_adb-tls-connect._tcp', 'adb pairing_auth']) {
    check(bytes.includes(token) === (edition === 'full'),
      abi + ' pairing marker ' + token + ' does not match ' + edition);
  }
}

function buildTools() {
  const sdk = process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT || join(homedir(), 'Android/Sdk');
  const root = resolve(sdk, 'build-tools');
  const tools = readdirSync(root).sort((a, b) => b.localeCompare(a, 'en', { numeric: true }))
    .find(v => parseInt(v) >= 35 && ['zipalign', 'dexdump', 'aapt2'].every(t => existsSync(join(root, v, t))));
  check(tools, 'Install Android SDK build-tools 35+ under ' + root);
  return join(root, tools);
}

function inspect(file, opts, tools) {
  const bundle = file.endsWith('.aab');
  const gradle = opts.gradle || bundle;
  const { abis, edition } = opts;
  const work = mkdtempSync(join(tmpdir(), 'parem-package-'));
  const invoke = (tool, ...args) => execFileSync(tool, args, {
    cwd: work, maxBuffer: 64 * 1024 * 1024, env: { ...process.env, LC_ALL: 'C' }, stdio: ['ignore', 'pipe', 'pipe'],
  });
  const sdk = (tool, ...args) => invoke(join(tools, tool), ...args).toString();
  const read = name => invoke('unzip', '-p', file, name);
  try {
    const names = invoke('unzip', '-Z1', file).toString().trimEnd().split('\n');
    const { dex, libs } = contents(names, abis, bundle, gradle);
    let apk = file;
    if (bundle) {
      bundleConfig(read('BundleConfig.pb'));
      // aapt2 understands a proto APK with these two entries at its root.
      writeFileSync(join(work, 'AndroidManifest.xml'), read('base/manifest/AndroidManifest.xml'));
      writeFileSync(join(work, 'resources.pb'), read('base/resources.pb'));
      apk = join(work, 'base.apk');
      invoke('zip', '-q0', apk, 'AndroidManifest.xml', 'resources.pb');
    } else {
      sdk('zipalign', '-c', '-P', '16', '4', file);
    }
    const xml = sdk('aapt2', 'dump', 'xmltree', '--file', 'AndroidManifest.xml', apk);
    const id = manifest(xml, edition, gradle, opts.release && releaseVersion(opts.tag));
    const resources = sdk('aapt2', 'dump', 'resources', apk);
    if (edition !== 'isolated') {
      const path = lockResource(xml, resources);
      if (bundle) {
        mkdirSync(join(work, 'res/xml'), { recursive: true });
        writeFileSync(join(work, path), read('base/' + path));
        invoke('zip', '-q0', apk, path);
      }
      lockFilter(sdk('aapt2', 'dump', 'xmltree', '--file', path, apk), gradle);
    }
    check(/string\/grayscale_pair_/.test(resources) === (edition === 'full'),
      'Unexpected grayscale pairing resources for ' + edition);
    if (edition !== 'full') check(!/Wireless debugging|Allow restricted settings|grayscale_grant_wifi/.test(resources),
      'Unexpected pairing or sideload help in ' + edition);
    const definitions = dex.map(name => {
      const bytes = read(name);
      check(!/L(?:androidx|kotlinx?)\//.test(bytes.toString('latin1')), 'Kotlin or AndroidX reference in ' + name);
      if (edition !== 'full') check(!bytes.includes('GrayscalePairing') && !bytes.includes(POST),
        'Unexpected pairing or notification reference in ' + name);
      writeFileSync(join(work, 'classes.dex'), bytes);
      return sdk('dexdump', 'classes.dex');
    });
    classes(definitions.join('\n'), edition, gradle);
    for (const [i, lib] of libs.entries()) {
      // zipalign skips compressed entries. Check the storage method too.
      if (!bundle) check(/\sstor\s/.test(invoke('unzip', '-Z', '-l', file, lib).toString()),
        'Compressed library in APK: ' + lib);
      const bytes = read(lib);
      writeFileSync(join(work, 'launcher.so'), bytes);
      elf(invoke('readelf', '-hlW', 'launcher.so').toString(), abis[i]);
      pairing(bytes, edition, abis[i]);
    }
    console.log('OK ' + file + ' (' + id + ', ' + edition + ', ' + abis.join(', ') + ', 16 KiB)');
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  let current = '';
  try {
    const opts = options(process.argv.slice(2));
    const tools = buildTools();
    for (current of opts.files) inspect(resolve(current), opts, tools);
  } catch (e) {
    console.error('FAIL ' + (current ? current + ' — ' : '') + e.message);
    process.exitCode = 1;
  }
}
