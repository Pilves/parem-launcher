import { test } from 'node:test';
import assert from 'node:assert/strict';
import { options, contents, elf, bundleConfig, manifest, lockResource, lockFilter, classes, pairing } from './check-package.mjs';

test('require an explicit edition and default to all four ABIs', () => {
  const { abis } = options(['play', 'app.apk']);
  assert.deepEqual(abis, ['arm64-v8a', 'armeabi-v7a', 'x86', 'x86_64']);
  assert.deepEqual(options(['isolated', '--abi', 'x86', 'app.apk']).abis, ['x86']);
  for (const args of [['other', 'bad.apk'], ['play'], ['full', 'a.jar'], ['isolated', 'a.aab'],
    ['isolated', '--gradle', 'a.apk'], ['play', '--abi', 'mips', 'app.apk']]) {
    assert.throws(() => options(args), args.join(' '));
  }
});

test('reject missing, duplicate, extra and nested libraries or DEX files', () => {
  const lib = 'lib/x86/libparem_launcher.so';
  const names = ['classes.dex', lib];
  assert.equal(contents(names, ['x86'], false).libs[0], lib);
  assert.throws(() => contents(names, ['x86', 'x86_64'], false));
  assert.deepEqual(contents(['base/dex/classes.dex', 'base/' + lib], ['x86'], true).dex, ['base/dex/classes.dex']);
  assert.deepEqual(contents([...names, 'classes2.dex'], ['x86'], false, true).dex, ['classes.dex', 'classes2.dex']);
  assert.throws(() => contents([...names, 'classes3.dex'], ['x86'], false, true));
  for (const file of [lib, 'lib/x86/libparem_core.so', 'assets/other.so', 'classes2.dex',
    'feature/dex/classes.dex', 'assets/lib.jar', 'META-INF/app.kotlin_module']) {
    assert.throws(() => contents([...names, file], ['x86'], false), file);
  }
});

test('check the ABI and every LOAD segment, including address congruence', () => {
  const header = 'Class: ELF64\nData: little endian\nMachine: AArch64\nType: DYN (Shared object file)\n';
  const first = ' LOAD 0x0000 0x0000 0x0 0x1000 0x1000 R 0x4000\n';
  const next = ' LOAD 0x1010 0x5010 0x0 0x1000 0x1000 R E 0x4000\n';
  elf(header + first + next, 'arm64-v8a');
  assert.throws(() => elf(header, 'arm64-v8a'), /no LOAD/);
  assert.throws(() => elf(header.replace('little', 'big') + first, 'arm64-v8a'), /AArch64/);
  assert.throws(() => elf(header + first, 'x86_64'), /X86-64/);
  assert.throws(() => elf(header + first + next.replace('0x4000', '0x1000'), 'arm64-v8a'), /16 KiB/);
  assert.throws(() => elf(header + first + next.replace('0x5010', '0x6010'), 'arm64-v8a'), /16 KiB/);
});

test('require a bundle to request 16 KiB alignment in the generated splits', () => {
  // BundleConfig.optimizations.uncompress_native_libraries from an AGP 8.9 bundle.
  const config = (enabled, page) => Buffer.from([18, 8, 10, 0, 18, 4, 8, enabled, 16, page]);
  bundleConfig(config(1, 2));
  bundleConfig(config(1, 3));
  for (const bytes of [config(0, 2), config(1, 1), Buffer.alloc(0), config(1, 2).subarray(0, 9),
    Buffer.concat([config(1, 2), config(1, 1)]), Buffer.from([128])]) {
    assert.throws(() => bundleConfig(bytes));
  }
});

const pkg = 'com.parem.launcher';
const launcher = [
  'E: manifest',
  '  A: package="com.parem.launcher.rust"',
  '  E: application',
  '    A: android:extractNativeLibs(0x010104ea)=false',
  '    E: activity',
  '      A: android:name(0x01010003)="com.parem.launcher.MainActivity"',
  '      A: android:exported(0x01010010)=true',
  '      E: intent-filter',
  '        E: category',
  '          A: android:name="android.intent.category.LAUNCHER"',
].join('\n');
const home = '\n        E: category\n          A: android:name="android.intent.category.HOME"';
const jobs = '\n    E: service\n      A: android:name="com.parem.launcher.rust.Jobs"' +
  ['INTERNET', 'ACCESS_NETWORK_STATE', 'RECEIVE_BOOT_COMPLETED', 'SET_WALLPAPER']
    .map(name => '\n  E: uses-permission\n    A: android:name="android.permission.' + name + '"').join('');
const post = '\n  E: uses-permission\n    A: android:name="android.permission.POST_NOTIFICATIONS"';
const receiver = '\n    E: receiver\n      A: android:name="com.parem.launcher.helper.GrayscalePairing$Receiver"\n      A: android:exported=false';

test('match application identity and real Home filters, excluding queries', () => {
  const play = launcher + home + jobs;
  manifest(play, 'play', false);
  assert.throws(() => manifest(play, 'play', true), /application ID/);
  const release = play.replace('.rust"', '"');
  assert.equal(manifest(release, 'play', true), pkg);
  const debug = play.replace('.rust"', '.debug"').replace('E: application', 'E: application\n    A: android:debuggable=true');
  assert.equal(manifest(debug, 'play', true), pkg + '.debug');
  assert.throws(() => manifest(launcher + '\n  E: queries\n    E: intent' + home, 'play', false), /Home/);
  const isolated = launcher.replace('.rust"', '.rust.isolated"');
  manifest(isolated, 'isolated', false);
  for (const extra of [home, post, '\n    E: service', '\n    E: receiver', '\n  E: uses-permission-sdk-23']) {
    assert.throws(() => manifest(isolated + extra, 'isolated', false));
  }
});

test('release packages must match the shared version and exclude test installs', () => {
  const expected = { name: 'v7.0.0', code: 114 };
  const xml = (launcher + home + jobs).replace('.rust"', '"')
    .replace('E: manifest', 'E: manifest\n  A: android:versionCode=114\n  A: android:versionName="v7.0.0"');
  assert.equal(options(['play', '--release', 'a.aab']).gradle, true);
  assert.throws(() => options(['full', '--release', '--abi', 'x86', 'a.apk']));
  assert.throws(() => options(['isolated', '--release', 'a.apk']));
  assert.throws(() => options(['full', '--tag', 'v7.0.0', 'a.apk']));
  assert.throws(() => options(['full', '--release', '--tag', 'v1/../v7', 'a.apk']));
  assert.equal(options(['full', '--release', '--tag', 'v7.0.0-rc.1', 'a.apk']).tag, 'v7.0.0-rc.1');
  assert.equal(manifest(xml, 'play', true, expected), pkg);
  for (const bad of [xml.replace('=114', '=113'), xml.replace('v7.0.0', 'v7.0.1'),
    xml.replace('E: application', 'E: application\n    A: android:testOnly=true'),
    xml.replace('E: application', 'E: application\n    A: android:debuggable=true').replace('launcher"', 'launcher.debug"')]) {
    assert.throws(() => manifest(bad, 'play', true, expected));
  }
});

test('match the compiled lock filter to the installed application IDs', () => {
  const xml = [
    'E: service',
    '  A: android:name="com.parem.launcher.helper.MyAccessibilityService"',
    '  A: android:permission="android.permission.BIND_ACCESSIBILITY_SERVICE"',
    '  A: android:exported=false',
    '  E: meta-data',
    '    A: android:name="android.accessibilityservice"',
    '    A: android:resource(0x01010025)=@0x7f080000',
  ].join('\n');
  const table = '    resource 0x7f080000 xml/accessibility_service_config\n      () (file) res/-N.xml type=XML';
  assert.equal(lockResource(xml, table), 'res/-N.xml');
  assert.equal(lockResource(xml.replace('@0x7f080000', '@xml/accessibility_service_config'),
    table.replace('-N', 'xml/accessibility_service_config').replace('type=XML', 'type=protoXML')),
    'res/xml/accessibility_service_config.xml');
  for (const bad of [xml.replace('7f080000', '7f080001'), xml.replace('BIND_', 'NOT_'), xml.replace('exported=false', 'exported=true')]) {
    assert.throws(() => lockResource(bad, table));
  }
  assert.throws(() => lockResource(xml, table.replace('-N', '../../escape')));
  const filter = [
    'E: accessibility-service',
    '  A: android:packageNames(0x01010381)="com.parem.launcher.rust"',
    '  A: android:accessibilityEventTypes(0x01010380)=0x00000001',
    '  A: android:accessibilityFlags(0x01010384)=0x00000001',
  ].join('\n');
  lockFilter(filter, false);
  assert.throws(() => lockFilter(filter, true), /package filter/);
  const upgrade = filter.replace(pkg + '.rust', pkg + '.debug,' + pkg);
  lockFilter(upgrade, true);
  assert.throws(() => lockFilter(upgrade, false));
  assert.throws(() => lockFilter(filter.replace('00000001', '00000003'), false));
  assert.throws(() => lockFilter(filter + '\n  A: android:canRetrieveWindowContent=true', false));
});

test('packaged scheduling needs the service, network, boot and wallpaper permissions', () => {
  for (const missing of ['.Jobs', 'INTERNET', 'ACCESS_NETWORK_STATE', 'RECEIVE_BOOT_COMPLETED', 'SET_WALLPAPER']) {
    assert.throws(() => manifest(launcher + home + jobs.replace(missing, 'missing'), 'play'), /Missing/);
  }
});

test('only Full declares the permission and private receiver together', () => {
  const play = launcher + home + jobs;
  manifest(play + receiver + post, 'full');
  for (const extra of [post, receiver]) {
    assert.throws(() => manifest(play + extra, 'play'));
    assert.throws(() => manifest(play + extra, 'full'));
  }
  assert.throws(() => manifest(play + receiver.replace('=false', '=true') + post, 'full'), /private/);
});

test('DEX is limited to Rust-generated adapters and Gradle resource classes', () => {
  const describe = name => "Class descriptor  : 'L" + name + ";'\n";
  const preview = ['MainActivity', 'ParemApp', 'rust/Listener', 'rust/Adapter', 'rust/ClockUpdates', 'rust/ClockFormat']
    .map(name => describe('com/parem/launcher/' + name)).join('');
  const core = preview + describe('com/parem/launcher/rust/ProfileChanges');
  const full = core + describe('com/parem/launcher/rust/LocalServices') +
    describe('com/parem/launcher/helper/GrayscalePairing$Receiver');
  classes(preview, 'isolated');
  classes(core, 'play');
  assert.throws(() => classes(preview, 'play'), /profile receiver/);
  assert.throws(() => classes(core, 'isolated'), /profile receiver/);
  classes(full, 'full');
  assert.throws(() => classes(core + core, 'play'), /Duplicate DEX/);
  classes(core + describe('com/parem/launcher/R$string'), 'play', true);
  assert.throws(() => classes(full, 'play'), /pairing/);
  assert.throws(() => classes(core, 'full'), /pairing/);
  assert.throws(() => classes(preview + describe('com/parem/launcher/rust/Jobs'), 'isolated'), /Isolated/);
  for (const bad of ['androidx/core/Text', 'kotlin/Unit', 'com/parem/launcher/HomeKt']) {
    assert.throws(() => classes(core + describe(bad), 'play'), /Unexpected DEX/);
  }
});

test('check the native pairing graph separately from DEX and resources', () => {
  const tokens = ['GrayscalePairing', 'android.permission.POST_NOTIFICATIONS', '_adb-tls-pairing._tcp',
    '_adb-tls-connect._tcp', 'adb pairing_auth'];
  pairing(Buffer.from(tokens.join('\0')), 'full', 'x86');
  pairing(Buffer.alloc(0), 'play', 'x86');
  for (const token of tokens) {
    assert.throws(() => pairing(Buffer.from(token), 'play', 'x86'));
    assert.throws(() => pairing(Buffer.from(tokens.filter(t => t !== token).join('\0')), 'full', 'x86'));
  }
});
