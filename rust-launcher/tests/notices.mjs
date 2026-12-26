#!/usr/bin/env node
// Writes third-party-notices.txt, which Settings › Licences shows, from the
// crates Cargo links into the Play and Full libraries on every Android ABI.
// Build and dev dependencies and crates for other platforms are listed by
// name only, so tests/notices.test.mjs can check the file against Cargo.lock.
// From rust-launcher, after Cargo.lock changes: node tests/notices.mjs
// A licence it cannot place stops it: read the crate's files and extend the rules.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const TARGETS = ['aarch64-linux-android', 'armv7-linux-androideabi', 'i686-linux-android', 'x86_64-linux-android'];
export const NOTICES = 'third-party-notices.txt';
// ring's LICENSE only points at the files that hold its texts.
const FILES = { ring: ['LICENSE', 'LICENSE-other-bits', 'LICENSE-BoringSSL'] };
const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;

/** `name version` of every package in a Cargo.lock except the launcher itself. */
export function lockedCrates(lock) {
  return [...lock.matchAll(/^name = "(.+)"\nversion = "(.+)"$/gm)]
    .map(([, name, version]) => `${name} ${version}`)
    .filter((crate) => !crate.startsWith('parem_launcher '))
    .sort();
}

/** `name version` of every crate the notices file lists, shipped or not. */
export function listedCrates(notices) {
  return [...notices.matchAll(/^- (\S+) ([^\s,]+)/gm)].map(([, name, version]) => `${name} ${version}`).sort();
}

/** The licences Parem uses: MIT where a crate offers it, otherwise every term. */
export function choose(expression) {
  return expression.split(' AND ').map((term) => {
    const ids = term.replace(/[()]/g, '').split(/ OR |\//).map((id) => id.trim());
    if (ids.includes('MIT')) return 'MIT';
    if (ids.length === 1) return ids[0];
    throw new Error(`no rule picks a licence from ${expression}`);
  });
}

// Hard-wrapped paragraphs read badly in a phone-wide text view, and so do the
// comment marks of a licence that is kept as source comments.
export function reflow(text) {
  return text.replace(/^\/\/ ?/gm, '').trim().split(/\n\s*\n/)
    .map((p) => p.split('\n').map((l) => l.trim()).join(' ').replace(/ (?=Copyright (\(c\)|©|\d))/g, '\n'))
    .join('\n\n');
}

function shipped() {
  const found = new Map();
  for (const features of [[], ['--features', 'full']]) {
    for (const target of TARGETS) {
      const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', target, ...features], { maxBuffer: 64 << 20 }));
      const packages = new Map(meta.packages.map((p) => [p.id, p]));
      const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
      // A crate reached on an earlier target can pull in different crates here.
      const seen = new Set();
      const queue = [meta.resolve.root];
      while (queue.length) {
        const node = nodes.get(queue.pop());
        for (const dep of node.deps) {
          if (seen.has(dep.pkg) || !dep.dep_kinds.some((k) => k.kind === null)) continue;
          seen.add(dep.pkg);
          found.set(dep.pkg, packages.get(dep.pkg));
          queue.push(dep.pkg);
        }
      }
    }
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
}

function licenceFile(dir, files, id) {
  const key = { 'Apache-2.0': 'apache', 'Unicode-3.0': 'unicode', 'BSD-3-Clause': 'bsd' }[id] ?? id.toLowerCase();
  const named = files.filter((f) => /^licen[cs]e/i.test(f) && f.toLowerCase().includes(key));
  const plain = files.filter((f) => /^licen[cs]e(\.(txt|md))?$/i.test(f));
  const [file] = named.length ? named : plain;
  if (named.length > 1 || (!file && id !== 'MIT')) throw new Error(`no single ${id} file in ${dir}`);
  // Some crates publish no licence file; their MIT entry names the authors.
  return file ? readFileSync(join(dir, file), 'utf8') : '';
}

function add(texts, text, pkg) {
  const key = reflow(text);
  texts.set(key, [...(texts.get(key) ?? []), `${pkg.name} ${pkg.version}`]);
}

function render() {
  const entries = [];
  const texts = new Map();
  for (const pkg of shipped()) {
    const dir = dirname(pkg.manifest_path);
    const files = readdirSync(dir);
    const ids = choose(pkg.license);
    const lines = [`- ${pkg.name} ${pkg.version}, ${ids.join(' and ')}`];
    for (const id of ids) {
      if (id === 'MIT') {
        const copyright = licenceFile(dir, files, id).split('\n').map((l) => l.trim()).filter((l) => /^copyright\b/i.test(l));
        const authors = pkg.authors.map((a) => a.replace(/\s*<.*>/, ''));
        lines.push(...(copyright.length ? copyright : authors.length ? [`Authors: ${authors.join(', ')}`] : [`The ${pkg.name} authors`]).map((l) => `  ${l}`));
        continue;
      }
      if (!FILES[pkg.name]) add(texts, licenceFile(dir, files, id), pkg);
    }
    for (const f of FILES[pkg.name] ?? []) add(texts, readFileSync(join(dir, f), 'utf8'), pkg);
    entries.push(lines.join('\n'));
  }
  const listed = new Set(entries.map((e) => listedCrates(e)[0]));
  const other = lockedCrates(readFileSync('Cargo.lock', 'utf8')).filter((c) => !listed.has(c));
  const sections = [...texts].map(([text, crates]) => `== ${crates.join(', ')} ==\n\n${text}`);
  return `Parem includes these Rust crates. Where a crate offers a choice of licences, Parem uses the one named. The licence texts follow the list.

${entries.join('\n')}

Build tools and crates for other platforms, not part of the app:
${other.map((c) => `- ${c}`).join('\n')}

== MIT License, for the crates marked MIT with the notices above ==

${MIT}

${sections.join('\n\n')}
`;
}

if (import.meta.url === `file://${process.argv[1]}`) writeFileSync(NOTICES, render());
