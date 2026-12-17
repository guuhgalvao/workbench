// Writes THIRD-PARTY-NOTICES.txt: the license texts of everything that goes
// into Workbench.exe and wb.exe (phase 24).
//
//   node scripts/release/notices.mjs [--out <file>] [--check]
//
// - The crates: the normal dependencies of workbench-app and wb for the
//   Windows target (`cargo tree`), with the license files of each package
//   (`cargo metadata` gives the folder of the source).
// - The npm packages: the production dependencies (`npm ls --omit=dev`),
//   which is what Vite bundles into the window.
// Packages with the same license text are listed together under one copy.
// A package with no license file gets the standard text of its license (MIT,
// BSD-2/3-Clause, ISC) with the authors it declares, or, for the MPL-2.0 and
// anything else, the address of the license and of its source.
// --check exits 1 when a package declares no license at all.
// Node 20+, no dependencies; run it after `cargo build` and `npm ci`.

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const opt = (name) => { const i = args.indexOf(`--${name}`); return i >= 0 ? args[i + 1] : null; };
const out = opt('out');
const check = args.includes('--check');
const TARGET = 'x86_64-pc-windows-msvc';
// npm is a .cmd on Windows and needs a shell; its arguments here are fixed
// words, so they go in one command line.
const run = (cmd, a) => {
  const o = { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 };
  return cmd === 'npm' ? execFileSync(`npm ${a.join(' ')}`, { ...o, shell: true }) : execFileSync(cmd, a, o);
};

const LICENSE_FILE = /^(licen[cs]e|copying|notice|copyright|unlicense)([-._].*)?$/i;

function licenseFiles(dir) {
  let names;
  try { names = fs.readdirSync(dir, { withFileTypes: true }); } catch { return []; }
  return names
    .filter((e) => e.isFile() && LICENSE_FILE.test(e.name))
    .map((e) => e.name)
    .sort()
    .map((n) => ({ name: n, text: fs.readFileSync(path.join(dir, n), 'utf8').replace(/\r\n/g, '\n').trim() }))
    .filter((f) => f.text);
}

// ---------------------------------------------------------------- crates

function crates() {
  const tree = run('cargo', ['tree', '-p', 'workbench-app', '-p', 'wb', '-e', 'normal', '--target', TARGET, '--prefix', 'none', '--format', '{p}']);
  const wanted = new Set();
  for (const line of tree.split(/\r?\n/)) {
    const m = line.match(/^(\S+) v(\S+)( \(([^)]*)\))?/);
    if (m && !(m[4] && !m[4].startsWith('*') && fs.existsSync(m[4]))) wanted.add(`${m[1]} ${m[2]}`);
  }
  const meta = JSON.parse(run('cargo', ['metadata', '--format-version', '1', '--filter-platform', TARGET]));
  const members = new Set(meta.workspace_members);
  const list = [];
  for (const p of meta.packages) {
    if (members.has(p.id) || !wanted.has(`${p.name} ${p.version}`)) continue;
    const dir = path.dirname(p.manifest_path);
    const files = licenseFiles(dir);
    if (p.license_file && !files.some((f) => f.name === path.basename(p.license_file))) {
      try { files.push({ name: path.basename(p.license_file), text: fs.readFileSync(path.join(dir, p.license_file), 'utf8').replace(/\r\n/g, '\n').trim() }); } catch { /* listed without the text */ }
    }
    list.push({ kind: 'crate', name: p.name, version: p.version, license: p.license || (p.license_file ? 'see the license file' : null), url: p.repository || null, authors: (p.authors || []).join(', '), files });
  }
  return list;
}

// ---------------------------------------------------------------- npm

function npmPackages() {
  const lines = run('npm', ['ls', '--omit=dev', '--all', '--parseable']).split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const root = path.resolve(lines[0] || '.');
  const seen = new Set();
  const list = [];
  for (const dir of lines) {
    if (path.resolve(dir) === root) continue;
    let pkg;
    try { pkg = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8')); } catch { continue; }
    const key = `${pkg.name} ${pkg.version}`;
    if (seen.has(key)) continue;
    seen.add(key);
    const license = typeof pkg.license === 'string' ? pkg.license : pkg.license?.type ?? (Array.isArray(pkg.licenses) ? pkg.licenses.map((l) => l.type).join(' OR ') : null);
    const repo = typeof pkg.repository === 'string' ? pkg.repository : pkg.repository?.url ?? null;
    const author = typeof pkg.author === 'string' ? pkg.author : pkg.author?.name ?? '';
    list.push({ kind: 'npm', name: pkg.name, version: pkg.version, license, url: repo, authors: author, files: licenseFiles(dir) });
  }
  return list;
}

// ---------------------------------------------------------------- standard texts

const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;
const ISC = `Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.`;
const BSD = (three) => `Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
   this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.
${three ? `
3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.
` : ''}
THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.`;
const STANDARD = { 'MIT': MIT, 'ISC': ISC, 'BSD-3-Clause': BSD(true), 'BSD-2-Clause': BSD(false) };

// The text for a package without a license file: the first license of its
// expression that has a standard text, with its declared authors.
function standardText(p) {
  const ids = (p.license || '').split(/\s+(?:OR|AND)\s+|\s*\/\s*|[()]/).map((s) => s.trim()).filter(Boolean);
  const id = ids.find((i) => STANDARD[i]);
  const source = p.url ? `Source: ${p.url}` : '';
  if (!id) {
    const lic = ids.includes('MPL-2.0') ? 'Mozilla Public License 2.0: https://mozilla.org/MPL/2.0/' : `License: ${p.license ?? 'not declared'}`;
    return { name: 'no license file; the declared license', text: [lic, source].filter(Boolean).join('\n') };
  }
  const who = p.authors ? p.authors.replace(/\s*<[^>]*>/g, '') : `the authors of ${p.name}`;
  return { name: `no license file; the standard ${id} text`, text: [`${id} License`, '', `Copyright (c) ${who}`, '', STANDARD[id], source ? '\n' + source : ''].join('\n').trim() };
}

// ---------------------------------------------------------------- output

const all = [...crates(), ...npmPackages()].sort((a, b) => a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
const label = (p) => `${p.name} ${p.version} (${p.kind === 'crate' ? 'Rust crate' : 'npm package'}; ${p.license ?? 'no license declared'})`;

const groups = new Map();
const noText = [];
for (const p of all) {
  if (!p.files.length) noText.push(p);
  for (const f of p.files.length ? p.files : [standardText(p)]) {
    const h = createHash('sha256').update(f.text).digest('hex');
    if (!groups.has(h)) groups.set(h, { text: f.text, packages: [] });
    groups.get(h).packages.push(`${label(p)}, ${f.name}`);
  }
}

const version = (() => { try { return fs.readFileSync('Cargo.toml', 'utf8').match(/\[workspace\.package\][^[]*?version\s*=\s*"([^"]+)"/)?.[1]; } catch { return null; } })();
const rule = '='.repeat(78);
const parts = [
  `Third-party software in Workbench${version ? ' ' + version : ''}`,
  '',
  'Workbench.exe and wb.exe include the Rust crates and the npm packages below.',
  'Each license text is given once, followed by the packages it covers.',
  'Workbench itself is under the MIT license (LICENSE.txt).',
  '',
  `${all.filter((p) => p.kind === 'crate').length} crates and ${all.filter((p) => p.kind === 'npm').length} npm packages:`,
  ...all.map((p) => `  ${label(p)}`),
];
if (noText.length) {
  parts.push('', 'These packages ship no license file; below, the standard text of their license:', ...noText.map((p) => `  ${label(p)}${p.url ? ' ' + p.url : ''}`));
}
for (const g of [...groups.values()].sort((a, b) => b.packages.length - a.packages.length || a.packages[0].localeCompare(b.packages[0]))) {
  parts.push('', rule, ...g.packages.map((s) => `- ${s}`), rule, '', g.text);
}
const text = parts.join('\n') + '\n';

if (out) {
  fs.writeFileSync(out, text);
  console.log(`wrote ${out}: ${all.length} packages, ${groups.size} license texts, ${noText.length} without a license file`);
} else {
  console.log(`${all.length} packages, ${groups.size} license texts, ${noText.length} without a license file (add --out <file> to write)`);
}
const undeclared = all.filter((p) => !p.license);
if (undeclared.length) {
  console.log(`no license declared: ${undeclared.map((p) => `${p.name} ${p.version}`).join(', ')}`);
  if (check) process.exit(1);
}
