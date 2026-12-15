import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';

function run(args, apk, { instrumentation = 'OK (1 test)', log = '' } = {}) {
  const cwd = mkdtempSync(join(tmpdir(), 'parem-release-'));
  try {
    mkdirSync(dirname(join(cwd, apk)), { recursive: true });
    writeFileSync(join(cwd, apk), '');
    // Replace every device interaction, including calls with redirected output.
    const stub = `
      adb() {
        case "$*" in
          'install -r '*) [[ $# == 3 ]] || return 1; echo "install $3" ;;
          'shell am instrument '*) echo "$*" >&2; echo "$RESULT" ;;
          'logcat -d '*) echo "$LOG" ;;
        esac
      }
      source "$0"
    `;
    return spawnSync('bash', ['-c', stub, resolve('scripts/minified-release-smoke.sh'), ...args], {
      cwd, encoding: 'utf8', env: { PAREM_INCIDENT_MONITORED: '1', RESULT: instrumentation, LOG: log },
    });
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
}

for (const flavour of ['full', 'play']) {
  test(`${flavour} uses the supplied Rust release or the legacy minified APK`, () => {
    const rust = `signed Rust ${flavour}.apk`;
    const kotlin = `app/build/outputs/apk/${flavour}/release/app-${flavour}-release.apk`;
    for (const [launcher, args, apk] of [['rust', [flavour, rust], rust], ['kotlin', [flavour], kotlin]]) {
      const result = run(args, apk);
      assert.equal(result.status, 0, result.stderr);
      assert.equal(result.stdout.split('\n')[0], 'install ' + apk);
      assert.ok(result.stdout.includes('-e launcher ' + launcher + ' -e class com.parem.smokedriver.ReleaseSmokeTest'));
    }
    assert.equal(run([flavour, 'missing.apk'], kotlin).status, 1);
  });
}

test('failed instrumentation and native crashes still fail the Rust smoke', () => {
  const args = ['play', 'signed.apk'];
  assert.equal(run(args, args[1], { instrumentation: 'FAILURES!!!' }).status, 1);
  assert.equal(run(args, args[1], { log: 'Fatal signal 11' }).status, 1);
});
