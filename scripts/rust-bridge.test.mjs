import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// Short JNI names contain no type information. A symbol can be present in
// every APK and still read the wrong register or argument on one CPU.
const types = new Map(Object.entries({
  jboolean: 'Boolean', u16: 'Char', i32: 'Int', i64: 'Long', f32: 'Float', f64: 'Double',
  JString: 'String', JIntArray: 'IntArray', JLongArray: 'LongArray', JFloatArray: 'FloatArray',
  JDoubleArray: 'DoubleArray', JByteArray: 'ByteArray', JCharArray: 'CharArray',
}));

function kotlinType(type) {
  const mapped = types.get(type.replace(/<'j>$/, ''));
  assert.ok(mapped, `Unknown Rust JNI type ${type}`);
  return mapped;
}

function signatures(source, pattern, rust) {
  const methods = new Map();
  for (const [, name, params, result] of source.matchAll(pattern)) {
    assert.ok(!methods.has(name), `JNI method ${name} must not be overloaded`);
    const args = params.split(',').map(p => p.trim()).filter(Boolean);
    if (rust) assert.match(args.shift(), /^_?env$/, name);
    const input = args.map(arg => {
      const field = arg.match(/^\w+\s*:\s*(\S+)$/);
      assert.ok(field, `Cannot read parameter ${arg} in ${name}`);
      return rust ? kotlinType(field[1]) : field[1];
    });
    methods.set(name, { input, output: rust ? kotlinType(result) : result.replace(/\?$/, '') });
  }
  const declarations = source.match(rust ? /^native!\(/gm : /^\s*external fun /gm) ?? [];
  assert.ok(methods.size > 0);
  assert.equal(methods.size, declarations.length, 'Unparsed JNI declaration');
  return methods;
}

test('Kotlin and Rust agree on every JNI parameter and return type', () => {
  const kotlin = readFileSync('app/src/main/java/com/parem/launcher/helper/NativeCore.kt', 'utf8');
  const rust = readFileSync('app/src/main/rust/src/lib.rs', 'utf8');
  const expected = signatures(kotlin, /external fun (\w+)\(([^)]*)\)\s*:\s*(\S+)/g, false);
  const actual = signatures(rust, /^native!\(\s*(\w+)\(([^)]*)\)\s*->\s*(\S+)/gm, true);
  assert.deepEqual(actual, expected);
});
