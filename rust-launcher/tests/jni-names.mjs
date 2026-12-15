#!/usr/bin/env node
// The compiler cannot check JNI: class, method and field names and their types are plain
// strings, and a typo is a crash on the phone. This looks up every one of them in the SDK's
// own API list, finds calls that are newer than minSdk without a version check around them,
// and checks that each ui.s("key") is a real string resource. A comment on the function that
// says "API 35" or "hidden API" accepts a call its caller guards, or one outside the SDK.
// From rust-launcher: node tests/jni-names.mjs [files or folders, default src]
// Needs ANDROID_HOME and JAVA_HOME (for javap), as the build does.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';

const MIN_SDK = 29;
const TYPE = String.raw`\[*(?:[BCDFIJSZ]|L[\w/$]+;)`;
const DESCRIPTOR = new RegExp(`^\\((?:${TYPE})*\\)(?:V|${TYPE})$`);
const CLASS = /^(?:android|androidx|java|javax|dalvik)(?:\/\w+)+(?:\$\w+)*$/;
const FIELD_TYPE = new RegExp(`^${TYPE}$`);
const NAME = /^\w+$/;
// Class files emitted by tools/src/adapters.rs are outside the SDK.
const ADAPTER_FIELDS = new Map([
  ['owner', 'Landroid/app/Activity;'], ['token', 'I'], ['nativeHandle', 'I'],
  ['count', 'I'], ['showedError', 'Z'],
  ['imeNext', 'Landroid/os/Message;'], ['imeShown', 'Z'], ['imeDuration', 'J'], ['imeStart', 'J'], ['imeController', 'Landroid/view/WindowInsetsAnimationController;'],
]);

/** String literals of a Rust file with their offsets. Comments and char literals are skipped. */
export function literals(source) {
  const found = [];
  const token = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|r(#*)"([\s\S]*?)"\1|"((?:[^"\\]|\\[\s\S])*)"|'(?:\\.[^']*|[^'\\])'/g;
  for (const match of source.matchAll(token)) {
    const text = match[2] ?? match[3];
    if (text !== undefined) found.push({ text, at: match.index, end: match.index + match[0].length });
  }
  return found;
}

/** `const NAME: &str = "…"` values, so that format!("(F){NAME}") can be checked too. */
function constants(source) {
  return new Map([...source.matchAll(/const (\w+): &(?:'static )?str =\s*"([^"]*)"/g)]
    .map(([, name, value]) => [name, value]));
}

export function parseApi(xml) {
  const classes = new Map();
  let current;
  for (const [, tag, attributes] of xml.matchAll(/<(class|extends|implements|method|field)\s((?:"[^"]*"|[^">])*)>/g)) {
    const name = attributes.match(/\bname="([^"]*)"/)[1].replaceAll('&lt;', '<');
    const since = Number(attributes.match(/\bsince="(\d+)/)?.[1] ?? current?.since ?? 1);
    if (tag === 'class') {
      current = { since, parents: [], methods: new Map(), fields: new Map() };
      classes.set(name, current);
    } else if (tag === 'method') current.methods.set(name, since);
    else if (tag === 'field') current.fields.set(name, since);
    else current.parents.push(name);
  }
  return classes;
}

function member(classes, owner, kind, name) {
  const found = classes.get(owner);
  if (!found) return undefined;
  const own = found[kind].get(name);
  if (own !== undefined) return own;
  for (const parent of found.parents) {
    const inherited = member(classes, parent, kind, name);
    if (inherited !== undefined) return Math.max(inherited, found.since);
  }
  return undefined;
}

/** The oldest version in which any class has this member: a receiver's type is not known here. */
function anywhere(classes, kind, name) {
  let oldest;
  for (const { [kind]: members, since } of classes.values()) {
    const own = members.get(name);
    if (own !== undefined) oldest = Math.min(oldest ?? Infinity, Math.max(own, since));
  }
  return oldest;
}

function lineOf(source, at) {
  return source.slice(0, at).split('\n').length;
}

/** The function around an offset up to it, with the comment above. Rustfmt puts `fn` at the start of its line. */
function enclosing(source, at) {
  const start = [...source.slice(0, at).matchAll(/(?:^[ \t]*\/\/[^\n]*\n)*^[ \t]*(?:pub(?:\([\w ]+\))? )?(?:unsafe )?(?:extern "system" )?fn /gm)].at(-1);
  return source.slice(start?.index ?? 0, at);
}

/** Offset just past the bracket that opens at `open`. String literals are stepped over. */
function closing(source, list, open) {
  let depth = 0;
  for (let i = open; i < source.length; i += 1) {
    const literal = list.find(({ at }) => at === i);
    if (literal) i = literal.end - 1;
    else if ('([{'.includes(source[i])) depth += 1;
    else if (')]}'.includes(source[i]) && (depth -= 1) === 0) return i + 1;
  }
  return source.length;
}

/** The literal that is argument or tuple item number `index` of the bracket at `open`. */
function item(source, list, open, index) {
  const end = closing(source, list, open);
  let seen = 0;
  for (let i = open + 1; i < end - 1; i += 1) {
    const literal = list.find(({ at }) => at === i);
    if (literal) {
      if (seen === index) return literal;
      i = literal.end - 1;
    } else if ('([{'.includes(source[i])) i = closing(source, list, i) - 1;
    else if (source[i] === ',') seen += 1;
  }
  return undefined;
}

/** A parameter list split at its top-level commas. */
function split(text) {
  const parts = [''];
  let depth = 0;
  for (const char of text) {
    if ('<([{'.includes(char)) depth += 1;
    else if ('>)]}'.includes(char)) depth -= 1;
    if (char === ',' && depth === 0) parts.push('');
    else parts[parts.length - 1] += char;
  }
  return parts.map((part) => part.trim());
}

/** The literals a variable can stand for: the items of its loop, or what callers of its
    function or closure pass. Empty when neither is written out in this file. */
function possible(source, list, at, name) {
  const before = source.slice(0, at);
  const loop = [...before.matchAll(/\bfor (\w+|\([^()]*\)) in \[/g)]
    .filter(([, names]) => new RegExp(`\\b${name}\\b`).test(names)).at(-1);
  const owner = [...before.matchAll(/\bfn (\w+)(?:<[^>]*>)?\s*\(|\blet (?:mut )?(\w+)\s*=\s*(?:move )?\|/g)]
    .map((match) => {
      const open = match.index + match[0].length;
      const end = match[1] ? closing(source, list, open - 1) - 1 : source.indexOf('|', open);
      return { index: match.index, callee: match[1] ?? match[2], parameters: split(source.slice(open, end)) };
    })
    .filter(({ parameters }) => parameters.some((part) => part === name || part.startsWith(`${name}:`))).at(-1);
  if (loop && (!owner || loop.index > owner.index)) {
    const open = loop.index + loop[0].length - 1;
    const end = closing(source, list, open);
    const index = loop[1].startsWith('(') ? loop[1].slice(1, -1).split(',').map((part) => part.trim()).indexOf(name) : -1;
    const inside = list.filter((literal) => literal.at > open && literal.at < end);
    if (index < 0) return inside;
    const found = [];
    for (let i = open + 1; i < end - 1; i += 1) {
      if (source[i] !== '(') continue;
      const literal = item(source, list, i, index);
      if (literal) found.push(literal);
      i = closing(source, list, i) - 1;
    }
    return found;
  }
  if (!owner) return [];
  const { parameters, callee } = owner;
  const index = parameters.findIndex((part) => part === name || part.startsWith(`${name}:`));
  const receiver = /^&?(?:mut )?self$/.test(parameters[0]) ? 1 : 0;
  return [...source.matchAll(new RegExp(`\\b${callee}\\s*\\(`, 'g'))]
    .filter(({ index: start }) => !/\bfn $/.test(source.slice(0, start)))
    .map((call) => item(source, list, call.index + call[0].length - 1, index - receiver))
    .filter(Boolean);
}

/** Findings for one file. Field types go through `fieldType(owner or undefined, name, type)`. */
export function check(source, classes, strings, fieldType = () => true) {
  const findings = [];
  const skipped = [];
  const list = literals(source);
  const names = constants(source);
  const expand = (text) => text.replace(/\{(\w+)\}/g, (whole, name) => names.get(name) ?? whole);
  const report = (at, text) => findings.push({ line: lineOf(source, at), text });
  const guard = (at, what, since) => {
    // A function may leave the check to its caller if its comment says so ("API 35").
    if (since > MIN_SDK && !new RegExp(`\\bsdk\\b|\\bAPI ${since}\\b`, 'i').test(enclosing(source, at))) {
      report(at, `${what} needs Android API ${since} and its function has no sdk check`);
    }
  };
  const hidden = (at) => /\bhidden API\b/i.test(enclosing(source, at));

  list.forEach(({ text: raw, at }, i) => {
    const text = expand(raw);
    const before = list[i - 1] && expand(list[i - 1].text);
    const twoBefore = list[i - 2] && expand(list[i - 2].text);
    if (CLASS.test(text) && !text.startsWith('androidx/')) {
      const found = classes.get(text);
      if (!found) report(at, `no class ${text}`);
      else guard(at, text, found.since);
      return;
    }
    if (DESCRIPTOR.test(text)) {
      const gap = source.slice(list[i - 1]?.end ?? 0, at);
      const variable = source.slice(0, at).match(/(\w+)\s*,\s*(?:&?format!\(\s*)?$/)?.[1];
      const adjacent = before !== undefined && /^\s*,\s*(?:&?format!\(\s*)?$/.test(gap);
      const callees = adjacent
        ? [{ name: before, at: list[i - 1].at, owner: twoBefore }]
        : (variable ? possible(source, list, at, variable) : []).map((literal) => ({ name: expand(literal.text), at: literal.at }));
      if (!callees.length) skipped.push(lineOf(source, at));
      for (const { name, at: where, owner } of callees) {
        if (name.startsWith('com/parem/') || owner?.startsWith('com/parem/')) continue; // tools/src/adapters.rs
        if (CLASS.test(name)) {
          const since = classes.get(name)?.methods.get(`<init>${text}`);
          if (since === undefined) report(where, `no constructor ${name}${text}`);
          else guard(where, `new ${name}`, since);
        } else if (NAME.test(name)) {
          const isStatic = owner !== undefined && CLASS.test(owner)
            && /call_static_method\s*\(\s*$/.test(source.slice(0, list[i - 2].at));
          const since = isStatic
            ? member(classes, owner, 'methods', name + text)
            : anywhere(classes, 'methods', name + text);
          if (since === undefined && !hidden(where)) report(where, `no method ${isStatic ? `${owner}.` : ''}${name}${text}`);
          else if (since !== undefined) guard(where, `${name}${text}`, since);
        }
      }
      return;
    }
    if (FIELD_TYPE.test(text) && /[gs]et_(?:static_)?field\s*\([^;]*$/.test(source.slice(Math.max(0, at - 400), at))) {
      const variable = source.slice(0, at).match(/(\w+)\s*,\s*$/)?.[1];
      const adjacent = before !== undefined && /^\s*,\s*$/.test(source.slice(list[i - 1].end, at));
      const fields = adjacent
        ? [{ text: before, at: list[i - 1].at, owner: twoBefore }]
        : (variable ? possible(source, list, at, variable) : []);
      if (!fields.length) skipped.push(lineOf(source, at));
      for (const { text: name, at: where, owner: literal } of fields) {
        if (!NAME.test(name)) continue;
        const owner = literal !== undefined && CLASS.test(literal) ? literal : undefined;
        if (!owner && ADAPTER_FIELDS.has(name)) {
          if (ADAPTER_FIELDS.get(name) !== text) report(where, `field ${name} is not of type ${text}`);
          continue;
        }
        const since = owner
          ? member(classes, owner, 'fields', name)
          : anywhere(classes, 'fields', name);
        if (since === undefined) report(where, `no field ${owner ? `${owner}.` : ''}${name}`);
        else if (!fieldType(owner, name, text)) report(where, `field ${name} is not of type ${text}`);
        else guard(where, `field ${name}`, since);
      }
    }
  });

  for (const match of source.matchAll(/\.s\(\s*"([^"]*)"\s*,?\s*\)/g)) {
    if (!strings.has(match[1])) report(match.index, `no string resource ${match[1]}`);
  }
  return Object.assign(findings, { skipped });
}

/** Field types from the SDK's stubs. api-versions.xml has only their names. */
function fieldTypes(classes, sdk) {
  const jar = join(sdk, 'platforms/android-36/android.jar');
  const javap = join(process.env.JAVA_HOME ?? '', 'bin/javap');
  const cache = new Map();
  const typesOf = (owner) => {
    if (!cache.has(owner)) {
      let text = '';
      try {
        text = execFileSync(javap, ['-s', '-cp', jar, owner.replaceAll('/', '.')], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
      } catch { /* a java.* class outside the stubs has no fields we use */ }
      cache.set(owner, new Map([...text.matchAll(/ (\w+);\n\s*descriptor: (\S+)/g)].map(([, name, type]) => [name, type])));
    }
    return cache.get(owner);
  };
  const holds = (owner, name, type) => typesOf(owner).get(name) === type
    || (classes.get(owner)?.parents ?? []).some((parent) => holds(parent, name, type));
  return (owner, name, type) => owner
    ? holds(owner, name, type)
    : [...classes].some(([candidate, { fields }]) => fields.has(name) && holds(candidate, name, type));
}

function rustFiles(path) {
  if (statSync(path).isFile()) return path.endsWith('.rs') ? [path] : [];
  return readdirSync(path).flatMap((name) => rustFiles(join(path, name)));
}

function stringKeys(folder) {
  return readdirSync(folder).filter((name) => name.endsWith('.xml')).flatMap((name) =>
    [...readFileSync(join(folder, name), 'utf8').matchAll(/<string name="([^"]+)"/g)].map(([, key]) => key));
}

function main() {
  const sdk = process.env.ANDROID_HOME;
  if (!sdk) throw new Error('set ANDROID_HOME to the Android SDK');
  const classes = parseApi(readFileSync(join(sdk, 'platforms/android-36/data/api-versions.xml'), 'utf8'));
  const fieldType = fieldTypes(classes, sdk);
  const paths = process.argv.length > 2
    ? process.argv.slice(2).map((path) => resolve(path))
    : [resolve(import.meta.dirname, '../src')];
  let root = paths[0];
  while (!existsSync(join(root, 'AndroidManifest.xml'))) {
    if (root === resolve(root, '..')) throw new Error(`${paths[0]} is not inside the launcher crate`);
    root = resolve(root, '..');
  }
  const strings = new Set([join(root, 'shared-res/values'), join(root, 'res/values')].flatMap(stringKeys));
  const full = new Set([...strings, ...stringKeys(join(root, 'res-full/values'))]);
  let count = 0;
  for (const file of paths.flatMap(rustFiles)) {
    const name = relative(process.cwd(), file);
    const source = readFileSync(file, 'utf8');
    const resources = source.includes('#[cfg(feature = "full")]') ||
      relative(root, file).startsWith('src/pairing') ? full : strings;
    const findings = check(source, classes, resources, fieldType);
    for (const { line, text } of findings) console.log(`${name}:${line}: ${text}`);
    for (const line of findings.skipped) console.log(`${name}:${line}: not checked, the name is not a literal here`);
    count += findings.length;
  }
  console.log(count ? `${count} problems` : 'JNI names, types and string keys match the SDK and resources');
  process.exitCode = count ? 1 : 0;
}

if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) main();
