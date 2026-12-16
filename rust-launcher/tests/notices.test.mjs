import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { choose, listedCrates, lockedCrates, NOTICES } from './notices.mjs';

const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');

test('the notices list exactly the crates in Cargo.lock; run node tests/notices.mjs after a change', () => {
  assert.deepEqual(listedCrates(read(NOTICES)), lockedCrates(read('Cargo.lock')));
});

test('a crate that offers MIT is used under MIT, other terms all apply', () => {
  assert.deepEqual(choose('MIT OR Apache-2.0'), ['MIT']);
  assert.deepEqual(choose('Apache-2.0/MIT'), ['MIT']);
  assert.deepEqual(choose('(MIT OR Apache-2.0) AND Unicode-3.0'), ['MIT', 'Unicode-3.0']);
  assert.deepEqual(choose('Apache-2.0 AND ISC'), ['Apache-2.0', 'ISC']);
  assert.throws(() => choose('Apache-2.0 OR ISC'));
});
