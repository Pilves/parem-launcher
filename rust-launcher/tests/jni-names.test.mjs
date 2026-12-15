import assert from 'node:assert/strict';
import { test } from 'node:test';
import { check, literals, parseApi } from './jni-names.mjs';

const api = parseApi(`
<class name="java/lang/Object" since="1">
  <method name="&lt;init>()V"/>
</class>
<class name="android/view/View" since="1">
  <extends name="java/lang/Object"/>
  <method name="&lt;init>(Landroid/content/Context;)V"/>
  <method name="setId(I)V"/>
  <method name="setStateDescription(Ljava/lang/CharSequence;)V" since="30"/>
  <field name="width"/>
</class>
<class name="android/widget/Button" since="1">
  <extends name="android/view/View"/>
  <method name="&lt;init>(Landroid/content/Context;)V"/>
  <method name="of(I)Landroid/widget/Button;"/>
</class>`);
const strings = new Set(['cancel']);
const problems = (source, types) => check(source, api, strings, types).map(({ text }) => text);

test('correct calls pass', () => {
  assert.deepEqual(problems(`fn a(ui: &mut Ui) {
    env.new_object("android/widget/Button", "(Landroid/content/Context;)V", &[]);
    env.call_method(&v, "setId", "(I)V", &[]);
    env.call_static_method("android/widget/Button", "of", "(I)Landroid/widget/Button;", &[]);
    env.get_field(&v, "width", "I");
    ui.s("cancel");
  }`), []);
});

test('generated callback fields must match the DEX types', () => {
  assert.deepEqual(problems(`fn a() {
    env.get_field(&v, "showedError", "Z");
    env.get_field(&v, "owner", "Landroid/app/Activity;");
    env.set_field(&v, "nativeHandle", "I", id.into());
    env.get_field(&v, "token", "I");
    env.set_field(&v, "count", "I", count.into());
  }`), []);
  assert.deepEqual(problems('fn a() { env.get_field(&v, "showedError", "I"); }'),
    ['field showedError is not of type I']);
  assert.deepEqual(problems('fn a() { env.get_field(&v, "showedEror", "Z"); }'),
    ['no field showedEror']);
});

test('each kind of mistake is found', () => {
  for (const [source, expected] of [
    ['"android/widget/Buton"', 'no class android/widget/Buton'],
    ['new_object("android/view/View", "()V")', 'no constructor android/view/View()V'],
    ['call_method(&v, "setID", "(I)V")', 'no method setID(I)V'],
    ['call_method(&v, "setId", "(J)V")', 'no method setId(J)V'],
    ['call_static_method("android/view/View", "of", "(I)Landroid/widget/Button;")', 'no method android/view/View.of(I)Landroid/widget/Button;'],
    ['get_field(&v, "wide", "I")', 'no field wide'],
    ['ui.s("cancle")', 'no string resource cancle'],
  ]) assert.deepEqual(problems(`fn a() { ${source}; }`), [expected], source);
  assert.deepEqual(problems('fn a() { get_field(&v, "width", "J"); }', () => false), ['field width is not of type J']);
});

test('a newer call needs a version check in its own function', () => {
  const call = 'call_method(&v, "setStateDescription", "(Ljava/lang/CharSequence;)V");';
  assert.deepEqual(problems(`fn a() { if state.sdk >= 30 { ${call} } }`), []);
  assert.equal(problems(`fn a() { state.sdk; }\nfn b() { ${call} }`).length, 1);
});

test('constants inside format strings are resolved, comments and own classes are ignored', () => {
  assert.deepEqual(problems(`const OWN: &str = "Landroid/widget/Button;";
    fn a() { call_method(&v, "of", &format!("(I){OWN}")); }`), []);
  assert.deepEqual(problems('fn a() { call_method(&v, "off", &format!("(I){OWN}")); }\nconst OWN: &str = "Landroid/widget/Button;";'),
    ['no method off(I)Landroid/widget/Button;']);
  assert.deepEqual(problems('// "android/Nothing"\nfn a() { new_object("com/parem/launcher/rust/Adapter", "(I)V"); }'), []);
  assert.deepEqual(literals(`'"' "a\\"b" r#"c"d"#`).map(({ text }) => text), ['a\\"b', 'c"d']);
});

test('names are followed through loops, closures and helper functions', () => {
  const source = (name) => `
    fn int(env: &mut JNIEnv, v: &Obj, name: &str) { env.call_method(v, name, "(I)V", &[]); }
    fn make(ui: &mut Ui, class: &str) { ui.env.new_object(class, "(Landroid/content/Context;)V", &[]); }
    fn a() {
      int(env, &v, "${name}");
      make(ui, "android/widget/Button");
      for method in ["setId", "${name}"] { call(ui, &v, method, "(I)V"); }
      for (title, method) in [("cancel", "${name}"), ("x", "setId")] { call(ui, method, "(I)V"); }
      let mut set = |method: &str| env.call_method(v, method, "(I)V", &[]);
      set("${name}");
    }`;
  assert.deepEqual(problems(source('setId')), []);
  assert.deepEqual(problems(source('setIdd')), Array(4).fill('no method setIdd(I)V'));
});

test('a name that cannot be followed is listed, not passed silently', () => {
  const found = check('fn a() { call(v, other(), "(I)V"); }', api, strings);
  assert.deepEqual([...found], []);
  assert.deepEqual(found.skipped, [1]);
});

test('field names are followed as well', () => {
  const source = (name) => `fn a() {
    for edge in ["width", "${name}"] { env.get_field(&v, edge, "I"); }
    let one = |field| env.get_field(&v, field, "I");
    one("${name}");
  }`;
  assert.deepEqual(problems(source('width')), []);
  assert.deepEqual(problems(source('depth')), ['no field depth', 'no field depth']);
});

test('a comment on the function can vouch for a guarded or hidden call', () => {
  const newer = 'fn a() { call_method(&v, "setStateDescription", "(Ljava/lang/CharSequence;)V"); }';
  assert.equal(problems(newer).length, 1);
  assert.deepEqual(problems(`/// API 30 and newer, as the caller checks.\n${newer}`), []);
  assert.equal(problems(`/// API 30\nfn b() {}\n${newer}`).length, 1);
  const secret = 'fn a() { call_method(&v, "expand", "()V"); }';
  assert.equal(problems(secret).length, 1);
  assert.deepEqual(problems(`// Hidden API, as in the Kotlin app.\n${secret}`), []);
});
