// Host-only. Mock every Android and Docker interaction, including reads.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

const setup = `
. ./safety.sh
. ./scenarios.sh
PARITY_CONTAINER=offline-emulator PARITY_DISPOSABLE=1 SERIAL=emulator-5554
ACTIVITY=com.parem.launcher.MainActivity
SELF_PKG=com.parem.launcher.debug PEER_PKG=com.parem.launcher.rust
SCENARIOS=(drawer-search)
DOWNLOAD=/sdcard/Download/parem_settings.json
DEVICE_WORK=/data/local/tmp/parem-parity.12345678
serial=$SERIAL qemu=1 owner="Users: UserInfo{0:Owner:4c13} running"
INVENTORY="package:android" LOCALE=en-US network=none
docker() { [ "$1" = inspect ] || exit 99; echo "$network"; }
A() { [ "$1" = get-serialno ] || exit 99; echo "$serial"; }
sh_() {
    case "$*" in
        "getprop ro.kernel.qemu"|"getprop ro.boot.qemu") echo "$qemu" ;;
        "getprop sys.boot_completed") echo 1 ;;
        "pm list users") echo "$owner" ;;
        "am get-current-user") echo 0 ;;
        "settings get system system_locales") echo "$LOCALE" ;;
        "pm list packages -u --user 0") echo "$INVENTORY" ;;
        *) echo "Unexpected command: $*" >&2; exit 99 ;;
    esac
}
`;

function run(script, env = {}) {
  const result = spawnSync('bash', ['-euo', 'pipefail', '-c', setup + script], {
    cwd: import.meta.dirname, encoding: 'utf8',
    env: { PATH: '/usr/bin:/bin', HERE: import.meta.dirname, ...env },
  });
  assert.doesNotMatch(result.stderr, /Unexpected command/);
  return result;
}

test('explicit disposable emulator, safe scenarios and one English user are mandatory', () => {
  const checks = 'guard_args "${SCENARIOS[@]}"; guard_device';
  const valid = run(checks);
  assert.equal(valid.status, 0, valid.stderr);
  for (const invalid of [
    'SERIAL=usb', 'SERIAL=emulator-100000', 'serial=emulator-5556', 'qemu=0',
    'PARITY_DISPOSABLE=0', 'network=bridge', 'PARITY_CONTAINER=--help',
    'SCENARIOS=(../out)', 'SCENARIOS=(nonexistent)', 'SCENARIOS=("drawer-search; date")',
    'owner="$owner UserInfo{10:Private:1}"', 'LOCALE=et-EE', 'INVENTORY=',
    'INVENTORY+=$\'\\npackage:com.parem.launcher.debug\'',
    'INVENTORY+=$\'\\npackage:com.parem.launcher.rust\'',
  ]) {
    const result = run(invalid + '; ' + checks);
    assert.equal(result.status, 1, invalid + ' ' + result.stderr);
    assert.match(result.stderr, /Parity refused:/);
  }
});

test('Camera actions require explicit selection and the same emulator guard', () => {
  const checks = 'guard_args camera-actions; guard_device';
  const optional = run('for s in "${ALL_SCENARIOS[@]}"; do if [ "$s" = camera-actions ]; then exit 90; fi; done; ' + checks);
  assert.equal(optional.status, 0, optional.stderr);
  for (const override of ['qemu=0', 'network=bridge', 'SERIAL=usb', 'PARITY_DISPOSABLE=0']) {
    assert.equal(run(override + '; ' + checks).status, 1);
  }
});

function scratch(t) {
  const work = mkdtempSync(join(tmpdir(), 'parem-parity-test-'));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  return work;
}

test('only debuggable allowlisted launchers pass APK verification', t => {
  const sdk = scratch(t);
  const tools = join(sdk, 'build-tools', '36.0.0');
  mkdirSync(tools, { recursive: true });
  writeFileSync(join(tools, 'aapt2'), '#!/bin/sh\necho "$BADGING"\n', { mode: 0o700 });
  const apk = `package: name='com.parem.launcher.rust'
launchable-activity: name='com.parem.launcher.MainActivity'
application-label:'Parem Rust'
uses-permission: name='android.permission.INTERNET'
native-code: 'x86_64'
application-debuggable`;
  const inspect = BADGING => run('inspect_apk fixture.apk', { ANDROID_HOME: sdk, BADGING });
  assert.equal(inspect(apk).status, 0);
  for (const bad of [apk.replace('.rust', ''), apk.replace('.rust', '.test'),
    apk.replace('application-debuggable', ''), apk.replace('MainActivity', 'Other'),
    apk.replace('native-code:', ''), apk.replace('INTERNET', 'OTHER')]) {
    assert.equal(inspect(bad).status, 1);
  }
});

test('pre-existing exports and changed installs are left untouched', t => {
  const WORK = scratch(t);
  assert.equal(run('remove_owned "$SELF_PKG"; remove_export', { WORK }).status, 0);
  const path = '/data/app/~~random/com.parem.launcher.debug-1/base.apk';
  writeFileSync(join(WORK, 'owned-com.parem.launcher.debug'), 'digest ' + path + '\n');
  const changed = run(`
    sh_() { if [ "$1" = pm ]; then echo "package:${path}"; else echo wrong-hash; fi; }
    remove_owned "$SELF_PKG"`, { WORK });
  assert.equal(changed.status, 1);
  assert.match(changed.stderr, /install changed/);
  const preserve = run(`
    sh_() { [ "$*" = "test -d /sdcard/Download" ]; }
    SCENARIOS=(transfer-self)
    preserve_download`);
  assert.equal(preserve.status, 1);
  assert.match(preserve.stderr, /pre-existing Download export/);
});

test('an opted-in export round trip never overwrites a new unrelated file', t => {
  const WORK = scratch(t);
  const script = `
    DOWNLOAD=$WORK/parem_settings.json
    SCENARIOS=(transfer-cross)
    sh_() { bash -c "$*"; }
    echo original > "$DOWNLOAD"
    PARITY_PRESERVE_DOWNLOAD_SHA256=$(sha256sum < "$DOWNLOAD" | cut -d' ' -f1)
    preserve_download
    test ! -f "$DOWNLOAD"
    echo unrelated > "$DOWNLOAD"
    if restore_download; then exit 90; fi
    grep -qx unrelated "$DOWNLOAD"
    rm "$DOWNLOAD"
    restore_download
    grep -qx original "$DOWNLOAD"`;
  const result = run(script, { WORK });
  assert.equal(result.status, 0, result.stderr);
});

test('only the unchanged file from a verified foreground export can be removed', t => {
  const WORK = scratch(t);
  const result = run(`
    PKG=$SELF_PKG DOWNLOAD=$WORK/parem_settings.json SCENARIO_DIR=$WORK TIMEOUT_S=2
    die() { return 1; }
    wait_foreground() { [ "$front" = "$1" ]; }
    sh_() { bash -c "$*"; }
    A() { [ "$*" = "exec-out cat $DOWNLOAD" ] && cat "$DOWNLOAD"; }
    front=$PKG
    if begin_export; then exit 90; fi
    echo installed > "$WORK/owned-$PKG"
    front=another
    if begin_export; then exit 91; fi
    front=$PKG
    echo unrelated > "$DOWNLOAD"
    if begin_export; then exit 92; fi
    if record_export; then exit 93; fi
    remove_export
    grep -qx unrelated "$DOWNLOAD"
    rm "$DOWNLOAD"
    begin_export
    echo generated > "$DOWNLOAD"
    record_export
    echo changed > "$DOWNLOAD"
    if remove_export; then exit 94; fi
    grep -qx changed "$DOWNLOAD"
    echo generated > "$DOWNLOAD"
    remove_export
    test ! -f "$DOWNLOAD"`, { WORK });
  assert.equal(result.status, 0, result.stderr);
});

test('tablet density restores an override or physical default and respects concurrent changes', t => {
  for (const original of ['reset', '360']) {
    const result = run(`
      override=$ORIGINAL
      sh_() {
        [ "$1 $2" = "wm density" ] || exit 99
        if [ $# = 3 ]; then override=$3; return 0; fi
        echo 'Physical density: 420'
        if [ "$override" != reset ]; then echo "Override density: $override"; fi
      }
      use_tablet_density 240
      test "$DENSITY" = 240 && test "$override" = 240
      restore_density
      test "$override" = "$ORIGINAL"
      use_tablet_density 240
      override=320
      if restore_density; then exit 90; fi
      test "$override" = 320
      override=240
      restore_density
      test "$override" = "$ORIGINAL"`, { WORK: scratch(t), ORIGINAL: original });
    assert.equal(result.status, 0, result.stderr);
  }
});

test('a failed cleanup can retain install evidence without invoking the device again', t => {
  const WORK = scratch(t);
  const result = run(`
    OUT=$WORK JAR=$WORK/dump.jar DEVICE_JAR=$DEVICE_WORK/dump.jar SAVED_DOWNLOAD=
    ORIGINAL_HOME=old/.Main ORIGINAL_FONT=1.0 ORIGINAL_NIGHT=no
    ORIGINAL_AUTOROTATE=0 ORIGINAL_ROTATION=0 ORIGINAL_ANIM=(window_animation_scale=0)
    echo probe > "$JAR"
    echo 'hash /data/app/id/base.apk' > "$WORK/owned-$SELF_PKG"
    echo 'reset 240' > "$WORK/density"
    record_recovery
    test -f "$WORK/owned-$SELF_PKG"
    cat "$OUT/recovery.txt"`, { WORK });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /^owned-com\.parem\.launcher\.debug=hash \/data\/app\/id\/base\.apk$/m);
  assert.match(result.stdout, /^probe=[0-9a-f]{64} \/data\/local\/tmp\/parem-parity\.12345678\/dump\.jar$/m);
  assert.match(result.stdout, /^density=reset 240$/m);
});

test('the same query replaces both AppCompat and Rust text, ignoring offscreen buttons', t => {
  const WORK = scratch(t);
  for (const reset of ['Clear query', 'Clear search']) {
    writeFileSync(join(WORK, 'current.xml'), `<hierarchy>
      <node visible="false" content-desc="Clear query" bounds="[0,0][100,100]"/>
      <node visible="true" content-desc="${reset}" bounds="[20,20][40,40]"/>
      <node visible="true" content-desc="Search apps…" bounds="[100,100][200,200]"/>
    </hierarchy>`);
    const result = run(`
      PKG=$SELF_PKG
      . ./lib.sh
      A() { exit 99; }
      tap() { echo "tap $(find_node "$@")"; }
      type_text() { echo "query $1"; }
      search "5 km to mi"`, { WORK });
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(result.stdout.trim().split('\n'), ['tap 30 30', 'tap 150 150', 'query 5 km to mi']);
  }
});

test('one successful verified install allows just one uninstall', t => {
  const WORK = scratch(t);
  const result = run(`
    echo test-apk > "$WORK/app.apk"
    sha=$(sha256sum < "$WORK/app.apk" | cut -d' ' -f1)
    apk_path=/data/app/~~random/com.parem.launcher.debug-1/base.apk
    sh_() {
        case "$*" in
          "pm list packages -u --user 0") echo package:android ;;
          "pm path --user 0 $SELF_PKG") echo "package:$apk_path" ;;
          "sha256sum $apk_path") echo "$sha $apk_path" ;;
          *) exit 99 ;;
        esac
    }
    A() {
        case "$*" in
          "shell -T pm install -R -t -S 9") cmp - "$WORK/app.apk" || exit 99 ;;
          "uninstall $SELF_PKG") echo removed >> "$WORK/trace" ;;
          *) exit 99 ;;
        esac
        echo Success
    }
    install_owned "$WORK/app.apk" "$SELF_PKG"
    remove_owned "$SELF_PKG"
    remove_owned "$SELF_PKG"
    cat "$WORK/trace"`, { WORK });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, 'removed\n');
});

test('a picker tap selects the app row instead of the identically named query', t => {
  const WORK = scratch(t);
  for (const field of ['EditText', 'AutoCompleteTextView']) {
    writeFileSync(join(WORK, 'current.xml'), `<hierarchy>
      <node text="Clock" class="android.widget.${field}" content-desc="Search apps…" bounds="[0,0][80,20]"/>
      <node text="Clock" class="android.widget.TextView" bounds="[0,100][80,120]"/>
    </hierarchy>`);
    const result = run(`
      PKG=$SELF_PKG
      . ./lib.sh
      A() { exit 99; }
      find_node app Clock`, { WORK });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, '40 110\n');
  }
});

test('the slot menu opens from either a textual or a described empty Home slot', t => {
  const WORK = scratch(t);
  for (const attr of ['text', 'content-desc']) {
    writeFileSync(join(WORK, 'current.xml'), `<hierarchy>
      <node visible="true" ${attr}="Long press to select app" bounds="[0,100][100,140]"/>
    </hierarchy>`);
    const result = run(`
      PKG=$SELF_PKG
      . ./lib.sh
      A() { exit 99; }
      wait_for() { return 0; }
      sh_() { echo "$*"; }
      open_screen slot-menu`, { WORK });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout.trim(), 'input swipe 50 120 50 120 900');
  }
});

test('Settings re-entry accepts a preserved scroll position only in the selected launcher', t => {
  const WORK = scratch(t);
  const check = (pkg, heading) => {
    writeFileSync(join(WORK, 'current.xml'), `<hierarchy>
      <node package="${pkg}" visible="false" text="Calm&#10;&#10;Focus"/>
      <node package="${pkg}" visible="true" content-desc="Hidden apps"/>
      <node package="${pkg}" visible="false" text="${heading}"/>
    </hierarchy>`);
    return run(`
      PKG=$SELF_PKG CUR=$WORK/current.xml TIMEOUT_S=0
      recent_dump() { return 0; }
      long_press_background() { return 0; }
      tap() { [ "$*" = "text Settings" ]; }
      dump() { return 0; }
      die() { return 1; }
      open_settings`, { WORK });
  };
  assert.equal(check('com.parem.launcher.debug', 'About Parem Launcher&#10;&#10;Privacy').status, 0);
  assert.equal(check('com.parem.launcher.rust', 'About Parem Launcher&#10;&#10;Privacy').status, 1);
  // A topic page's title has no hint, so it is not the root.
  assert.equal(check('com.parem.launcher.debug', 'About Parem Launcher').status, 1);
  assert.equal(check('com.parem.launcher.debug', 'Other').status, 1);
});

test('navigation reset dismisses a residual sheet without sending Back on Home', () => {
  const mocks = `
    home() { echo HOME; }
    has() { [ "$sheet" = closed ]; }
    key() { echo "$1"; sheet=closed; }
    settle() { echo settled; }
    wait_for() { has "$@"; }
  `;
  for (const [sheet, expected] of [['closed', 'HOME'], ['open', 'HOME\nBACK\nsettled\nHOME']]) {
    const result = run(mocks + 'reset_navigation', { sheet });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout.trim(), expected);
  }
});

test('process death waits for the selected Home activity to stop with saved state', () => {
  const task = (pkg, saved, state) => `* Hist  #0: ActivityRecord{1 u0 ${pkg}/com.parem.launcher.MainActivity t5}
    mHaveState=${saved} mIcicle=Bundle
    state=${state} delayedResume=false`;
  const check = dump => run('PKG=$SELF_PKG; saved_background_task <<< "$DUMP"', { DUMP: dump });
  const peer = task('com.parem.launcher.rust', true, 'STOPPED');
  for (const [saved, state] of [[false, 'STOPPED'], [true, 'PAUSED'], [false, 'STOPPING']]) {
    const self = task('com.parem.launcher.debug', saved, state);
    assert.equal(check(self + '\n' + peer).status, 1);
    assert.equal(check(peer + '\n' + self).status, 1);
  }
  assert.equal(check(task('com.parem.launcher.debug', true, 'STOPPED')).status, 0);
});

test('background gestures avoid full-width slots and clipped controls require scrolling', t => {
  const WORK = scratch(t);
  writeFileSync(join(WORK, 'current.xml'), `<hierarchy>
    <node visible="true" long-clickable="true" bounds="[0,0][1000,2000]"/>
    <node visible="true" clickable="true" text="Web" bounds="[0,700][1000,1300]"/>
    <node visible="true" clickable="true" text="Clipped" bounds="[20,1988][980,2000]"/>
    <node visible="false" clickable="true" text="Offscreen" bounds="[0,0][1000,700]"/>
  </hierarchy>`);
  const result = run(`
    PKG=$SELF_PKG
    . ./lib.sh
    A() { exit 99; }
    background_point 1000 2000
    MIN_TARGET_HEIGHT=84 find_node text Clipped
    TAP_FRACTION=0.8 find_node text Web`, { WORK });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(result.stdout.trim().split('\n'), ['870 460', '800 1000']);
});
