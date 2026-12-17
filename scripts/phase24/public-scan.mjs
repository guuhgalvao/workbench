#!/usr/bin/env node
// Finds what must not be published: personal paths, e-mails, secrets,
// sensitive file names and the private terms of the maintainer (names of
// projects, clients, databases, the PC), in the files, their names, the text
// chunks of PNGs and, with --history, the commits and their metadata.
//
// It never prints a value: only the kind, the file (or commit) and the count.
// The private terms live outside git, in .git/info/public-scan-terms.txt:
//   one term per line; "term => replacement" also gives the replacement used
//   by --replace; "# ..." is a comment; a term with a backslash also matches
//   "/" and "\\" in its place.
//
// Usage (from the repository root, Node 20+, no dependencies):
//   node scripts/phase24/public-scan.mjs                 the tracked files
//   node scripts/phase24/public-scan.mjs --history [<rev-range>]
//   node scripts/phase24/public-scan.mjs --init-terms    write the candidate terms
//   node scripts/phase24/public-scan.mjs --replace [--apply]
//   node scripts/phase24/public-scan.mjs --self-test     the decoys
// Options: --terms <file>, --no-terms, --dir <repo>, --json.
// Exit code: 0 clean, 1 findings, 2 usage or error.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';

const BS = '\\';

// ---------------------------------------------------------------- patterns

// Generic patterns, safe to run anywhere (CI included).
const USER_PATH = /[A-Za-z]:(?:\\\\|\\|\/)+Users(?:\\\\|\\|\/)+([^\\\/\s"'`<>|*?:;,)\]}]+)/gi;
const POSIX_USER_PATH = /\/(?:c|mnt\/c)\/Users\/([^\/\s"'`<>|*?:;,)\]}]+)/gi;
// Placeholders and the accounts that are not a person: a variable, or one of
// the names the tests and the scripts make up (the whole name).
const USER_OK = /^(?:%[A-Za-z_]+%.*|\$.*|<.*|\{.*|\.\.\.|…|\*|Public|Default|All|runneradmin|runner|WDAGUtilityAccount|you|voce|me|user|username|USERNA~1|ABCDEF~1|name|dev|fake|bait-user|A|Ana|João|x)$/i;
const EMAIL = /[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.(?!(?:png|svg|jpe?g|ico|gif|webp|js|mjs|ts|tsx|json|md|rs|css|html)\b)[A-Za-z]{2,}/g;
// No person has a mailbox at github.com: those are URLs with a user (git@, token@).
const EMAIL_OK = /@(?:(?:users\.)?noreply\.github\.com|github\.com|example\.(?:com|org|net)|[a-z0-9-]+\.(?:test|localhost|example|invalid)|anthropic\.com)$|^noreply@/i;
const SECRETS = [
  ['github-token', /\bgh[pousr]_[A-Za-z0-9]{36}\b|\bgithub_pat_[A-Za-z0-9_]{40,}/g],
  ['aws-key', /\bAKIA[0-9A-Z]{16}\b/g],
  ['private-key', /-----BEGIN [A-Z ]*PRIVATE KEY-----/g],
  ['slack-token', /\bxox[baprs]-[A-Za-z0-9-]{10,}/g],
  ['api-key', /\bsk-(?:ant-)?[A-Za-z0-9_-]{32,}/g],
  ['google-key', /\bAIza[0-9A-Za-z_-]{35}\b/g],
  ['jwt', /\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\./g],
];
const SENSITIVE_NAME = /(?:^|\/)(?:\.env(?:\..*)?|id_rsa|id_ecdsa|id_ed25519|.*\.(?:pem|key|pfx|p12|dpapi|kdbx|sqlite3?|db3?|sql|dump))$/i;
// Paths whose generic findings are accepted, one "regex kind" per line.
const ALLOW_FILE = 'scripts/phase24/public-scan-allow.txt';

// ---------------------------------------------------------------- helpers

function git(dir, args, opts = {}) {
  return execFileSync('git', args, { cwd: dir, encoding: opts.buffer ? 'buffer' : 'utf8', maxBuffer: 1 << 30, stdio: ['ignore', 'pipe', 'pipe'] });
}

function regexFor(term) {
  let body = '';
  for (const ch of term) {
    if (ch === BS) body += '(?:\\\\\\\\|\\\\|/)+';
    else if (/[A-Za-z0-9]/.test(ch)) body += ch;
    else body += '\\' + ch;
  }
  const edge = /^[A-Za-z0-9]/.test(term) ? '(?<![A-Za-z0-9])' : '';
  const tail = /[A-Za-z0-9]$/.test(term) ? '(?![A-Za-z0-9])' : '';
  return new RegExp(edge + body + tail, 'gi');
}

function readTerms(file) {
  if (!file || !fs.existsSync(file)) return [];
  const out = [];
  fs.readFileSync(file, 'utf8').split(/\r?\n/).forEach((raw, i) => {
    const line = raw.trim();
    if (!line || line.startsWith('#')) return;
    const [term, rep] = line.split(/\s*=>\s*/);
    if (term.length < 3) return;
    out.push({ id: `term#${i + 1}`, term, rep: rep ?? null, re: regexFor(term) });
  });
  // Longest first: a full name before its parts.
  return out.sort((a, b) => b.term.length - a.term.length);
}

function readAllow(dir) {
  const f = path.join(dir, ALLOW_FILE);
  if (!fs.existsSync(f)) return [];
  return fs.readFileSync(f, 'utf8').split(/\r?\n/).map(l => l.trim()).filter(l => l && !l.startsWith('#')).map(l => {
    const [re, kind] = l.split(/\s+/);
    return { re: new RegExp(re), kind };
  });
}

function count(re, text) {
  re.lastIndex = 0;
  return (text.match(re) || []).length;
}

function userPathHits(text) {
  let n = 0;
  for (const re of [USER_PATH, POSIX_USER_PATH]) {
    re.lastIndex = 0;
    let m;
    while ((m = re.exec(text))) if (!USER_OK.test(m[1])) n++;
  }
  return n;
}

function emailHits(text) {
  EMAIL.lastIndex = 0;
  return (text.match(EMAIL) || []).filter(e => !EMAIL_OK.test(e)).length;
}

// The text of a PNG: tEXt, zTXt and iTXt chunks.
function pngText(buf) {
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  if (buf.length < 8 || !buf.subarray(0, 8).equals(sig)) return '';
  let off = 8, text = '';
  while (off + 8 <= buf.length) {
    const len = buf.readUInt32BE(off);
    const type = buf.toString('latin1', off + 4, off + 8);
    const data = buf.subarray(off + 8, off + 8 + len);
    if (type === 'tEXt') text += data.toString('latin1') + '\n';
    else if (type === 'zTXt') {
      const z = data.indexOf(0);
      try { text += data.toString('latin1', 0, z) + ' ' + zlib.inflateSync(data.subarray(z + 2)).toString('latin1') + '\n'; } catch { text += '\n'; }
    } else if (type === 'iTXt') {
      const k = data.indexOf(0);
      const compressed = data[k + 1] === 1;
      let p = k + 3;
      p = data.indexOf(0, p) + 1; // language tag
      p = data.indexOf(0, p) + 1; // translated keyword
      const rest = data.subarray(p);
      try { text += data.toString('utf8', 0, k) + ' ' + (compressed ? zlib.inflateSync(rest) : rest).toString('utf8') + '\n'; } catch { text += '\n'; }
    }
    if (type === 'IEND') break;
    off += 12 + len;
  }
  return text;
}

// ---------------------------------------------------------------- scanning

class Findings {
  constructor(allow) { this.items = new Map(); this.allow = allow; }
  add(kind, where, n = 1) {
    if (!n) return;
    // In the history, a path comes as "commit <sha> <path>": the allow list
    // matches the path.
    const file = where.replace(/^commit [0-9a-f]+ /, '');
    if (this.allow.some(a => a.kind === kind && a.re.test(file))) return;
    const k = kind + '\u0000' + where;
    this.items.set(k, (this.items.get(k) || 0) + n);
  }
  get size() { return this.items.size; }
  list() {
    return [...this.items].map(([k, n]) => { const [kind, where] = k.split('\u0000'); return { kind, where, count: n }; })
      .sort((a, b) => a.kind.localeCompare(b.kind) || a.where.localeCompare(b.where));
  }
}

function scanText(f, where, text, terms, { generic = true } = {}) {
  if (generic) {
    f.add('user-path', where, userPathHits(text));
    f.add('email', where, emailHits(text));
    for (const [kind, re] of SECRETS) f.add(kind, where, count(re, text));
  }
  for (const t of terms) f.add(t.id, where, count(t.re, text));
}

function scanName(f, name, terms) {
  if (SENSITIVE_NAME.test(name)) f.add('sensitive-name', name);
  for (const t of terms) f.add(t.id + ' (in the name)', name, count(t.re, name));
  f.add('user-path (in the name)', name, userPathHits(name));
}

function scanTree(dir, terms, allow) {
  const f = new Findings(allow);
  const files = git(dir, ['ls-files', '-z']).split('\0').filter(Boolean);
  for (const rel of files) {
    scanName(f, rel, terms);
    let buf;
    try { buf = fs.readFileSync(path.join(dir, rel)); } catch { continue; }
    if (/\.png$/i.test(rel)) { scanText(f, rel + ' (png text)', pngText(buf), terms); continue; }
    if (buf.includes(0)) continue;
    scanText(f, rel, buf.toString('utf8'), terms);
  }
  return { findings: f, files: files.length };
}

function scanHistory(dir, terms, allow, range) {
  const f = new Findings(allow);
  const rev = range ? [range] : ['--all'];
  // Metadata: identities and messages.
  const meta = git(dir, ['log', ...rev, '--format=%H%x00%an%x00%ae%x00%cn%x00%ce%x00%B%x01']);
  let commits = 0;
  for (const rec of meta.split('\u0001')) {
    const [h, an, ae, cn, ce, body] = rec.replace(/^\s+/, '').split('\u0000');
    if (!h) continue;
    commits++;
    const c = h.slice(0, 9);
    for (const e of [ae, ce]) if (e && !EMAIL_OK.test(e) && !/^noreply@github\.com$/i.test(e)) f.add('email (identity)', 'commit ' + c);
    // GitHub signs a squash merge with the name of the profile, which is
    // public there: only that author is accepted (decided on 2026-12-17).
    const merged = cn === 'GitHub' && ce === 'noreply@github.com';
    scanText(f, 'commit ' + c + ' (identity)', merged ? cn : `${an}\n${cn}`, terms, { generic: false });
    scanText(f, 'commit ' + c + ' (message)', body || '', terms);
  }
  // Content: every added or removed line, per commit and file.
  const log = git(dir, ['log', ...rev, '-p', '--no-color', '--no-ext-diff', '--format=@@C %H']);
  let cur = '', file = '';
  const per = new Map();
  for (const line of log.split('\n')) {
    if (line.startsWith('@@C ')) { cur = line.slice(4, 13); continue; }
    if (line.startsWith('+++ b/')) { file = line.slice(6); scanName(f, file, terms); continue; }
    if (line.startsWith('diff --git ') || line.startsWith('--- ') || line.startsWith('+++ ')) continue;
    if (line[0] !== '+' && line[0] !== '-') continue;
    const key = `commit ${cur} ${file}`;
    per.set(key, (per.get(key) || '') + line + '\n');
  }
  for (const [where, text] of per) scanText(f, where, text, terms);
  // Binary blobs that are PNGs: their text chunks, once per blob.
  const blobs = git(dir, ['rev-list', '--objects', ...rev]).split('\n').filter(l => /\.png$/i.test(l));
  const seen = new Set();
  for (const l of blobs) {
    const [sha, ...p] = l.split(' ');
    if (seen.has(sha)) continue;
    seen.add(sha);
    scanText(f, 'blob ' + sha.slice(0, 9) + ' ' + p.join(' ') + ' (png text)', pngText(git(dir, ['cat-file', 'blob', sha], { buffer: true })), terms);
  }
  return { findings: f, commits };
}

// ---------------------------------------------------------------- terms

function initTerms(dir, file) {
  if (fs.existsSync(file)) {
    console.error(`refused: ${path.relative(dir, file)} already exists (edit it, or move it away first)`);
    return 2;
  }
  const lines = [
    '# Private terms of the public scan: never commit this file.',
    '# One term per line. Only the user folder has "term => replacement" (--replace):',
    '# a project, database or person name is removed by hand, never swapped for another.',
    '# Review every line: delete generic words, add the clients that were never a folder.',
    '',
  ];
  const seen = new Set();
  const put = (cat, term, rep, active = true) => {
    if (!term || term.length < 3) return;
    const k = term.toLowerCase();
    if (seen.has(k)) return;
    seen.add(k);
    lines.push(`${active ? '' : '# '}${term}${rep ? ' => ' + rep : ''}    `.trimEnd());
    counts[cat] = (counts[cat] || 0) + 1;
  };
  const counts = {};
  const sh = (cmd, args) => { try { return execFileSync(cmd, args, { encoding: 'utf8', cwd: dir }).trim(); } catch { return ''; } };
  const home = os.homedir();
  const leaf = path.basename(home);
  lines.push('# the user folder');
  put('user', `C:${BS}Users${BS}${leaf}`, '%USERPROFILE%');
  const short = sh('cmd', ['/c', `for %I in ("${home}") do @echo %~sI`]);
  if (short) put('user', path.win32.basename(short), 'USERNA~1');
  put('user', leaf);
  lines.push('', '# the name and the e-mail');
  const name = sh('git', ['config', 'user.name']);
  if (name) {
    put('name', name);
    const plain = s => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '');
    if (plain(name) !== name) put('name', plain(name));
    for (const p of [...name.split(/\s+/), ...leaf.split(/\s+/)]) { put('name', p); put('name', plain(p)); }
  }
  const email = sh('git', ['config', 'user.email']);
  if (email) { put('email', email); put('email', email.split('@')[0]); }
  lines.push('', '# the PC');
  put('pc', os.hostname());
  const dirs = d => { try { return fs.readdirSync(d, { withFileTypes: true }).filter(e => e.isDirectory()).map(e => e.name); } catch { return []; } };
  const root = process.env.WB_ROOT || 'C:\\workbench';
  const generic = new Set(['test', 'tests', 'demo', 'apps', 'site', 'sites', 'blog', 'laravel', 'wordpress', 'workbench', 'example', 'sample', 'public', 'admin', 'default', 'next', 'expo', 'vite', 'react', 'vue', 'svelte', 'node', 'python', 'java', 'www']);
  lines.push('', '# the projects (folders of www and apps, and of the Laragon); the commented lines are pieces of a name');
  const projects = [...dirs(path.join(root, 'www')), ...dirs(path.join(root, 'apps')).filter(n => n !== 'workbench' && n !== 'workbench-archive'), ...dirs('C:\\laragon\\www')];
  for (const p of projects) {
    if (generic.has(p.toLowerCase())) continue;
    put('project', p);
    for (const part of p.split(/[-_.]/)) if (part.length >= 5 && !generic.has(part.toLowerCase())) put('project-part', part, null, false);
  }
  lines.push('', '# the MySQL databases of this PC');
  const sys = new Set(['mysql', 'sys', 'performance_schema', 'information_schema']);
  // MySQL keeps a "-" of a database name as "@002d" in the folder name.
  const dbName = d => d.replace(/@([0-9a-f]{4})/gi, (_, h) => String.fromCharCode(parseInt(h, 16)));
  for (const d of dirs(path.join(root, 'data', 'mysql', '8.4'))) if (!sys.has(d) && !d.startsWith('#')) put('db', dbName(d));
  lines.push('', '# the clients and anything else (add below)', '');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, lines.join('\n') + '\n');
  console.log(`wrote ${path.relative(dir, file)}: ${JSON.stringify(counts)} (commented pieces are off)`);
  return 0;
}

function replace(dir, terms, apply) {
  const reps = terms.filter(t => t.rep !== null);
  const files = git(dir, ['ls-files', '-z']).split('\0').filter(Boolean);
  let changed = 0;
  const report = [];
  for (const rel of files) {
    if (rel.startsWith('scripts/phase24/public-scan')) continue;
    const full = path.join(dir, rel);
    let buf;
    try { buf = fs.readFileSync(full); } catch { continue; }
    if (buf.includes(0)) continue;
    const text = buf.toString('utf8');
    let out = text, n = 0;
    for (const t of reps) {
      t.re.lastIndex = 0;
      out = out.replace(t.re, m => { n++; return keepCase(m, t.rep); });
    }
    if (n) {
      changed++;
      report.push({ file: rel, count: n });
      if (apply) fs.writeFileSync(full, out);
    }
  }
  report.forEach(r => console.log(`${apply ? 'replaced' : 'would replace'} ${r.count}  ${r.file}`));
  console.log(`${changed} file(s)${apply ? '' : ' (simulation: add --apply)'}`);
  return 0;
}

// The case of the match: UPPER, Capitalized or as written in the map.
function keepCase(m, rep) {
  if (m.length > 1 && m === m.toUpperCase() && m !== m.toLowerCase()) return rep.toUpperCase();
  if (m[0] !== m[0].toLowerCase() && /[a-z]/.test(rep[0])) return rep[0].toUpperCase() + rep.slice(1);
  return rep;
}

// ---------------------------------------------------------------- self-test

function selfTest() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'public-scan-'));
  const g = (...a) => git(tmp, a);
  try {
    g('init', '-q');
    g('config', 'user.name', 'Clean Bot');
    g('config', 'user.email', 'bot@users.noreply.github.com');
    const terms = path.join(tmp, 'terms.txt');
    fs.writeFileSync(terms, 'decoyclientx => cliente\nDecoy Person\n');
    const w = (p, c) => { fs.mkdirSync(path.dirname(path.join(tmp, p)), { recursive: true }); fs.writeFileSync(path.join(tmp, p), c); };
    const token = 'ghp_' + 'A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8';
    w('clean.txt', 'C:\\Users\\%USERNAME%\\x  C:\\Users\\Public  dev@example.com  noreply@github.com\n');
    w('path.txt', 'see C:\\Users\\Decoy Person\\AppData and C:\\\\Users\\\\decoy2\\\\x\n');
    w('mail.txt', 'contact: someone.real@mail-decoy.net\n');
    w('secret.txt', `token=${token}\n-----BEGIN OPENSSH PRIVATE KEY-----\n`);
    w('term.txt', 'the project DecoyClientX is here\n');
    w('docs/decoyclientx-notes.md', 'nothing\n');
    w('.env', 'APP_KEY=x\n');
    w('shot.png', makePng('Comment', 'made for decoyclientx'));
    g('add', '-A');
    g('commit', '-q', '-m', 'add files');
    // History-only decoys: a removed file, a message and an identity.
    w('gone.txt', 'old note about decoyclientx\n');
    g('add', '-A');
    g('commit', '-q', '-m', 'note');
    fs.rmSync(path.join(tmp, 'gone.txt'));
    g('add', '-A');
    g('-c', 'user.email=real.person@mail-decoy.net', 'commit', '-q', '-m', 'remove the note of Decoy Person');

    // The author of a merge made by GitHub is accepted, its message is not;
    // the same author in any other commit is found.
    const as = (author, committer, email, msg) => {
      g('-c', 'user.name=' + committer, '-c', 'user.email=' + email, 'commit', '-q', '--allow-empty', '-m', msg, '--author', author + ' <bot@users.noreply.github.com>');
      return 'commit ' + g('rev-parse', 'HEAD').slice(0, 9);
    };
    const merge = as('Decoy Person', 'GitHub', 'noreply@github.com', 'merge (#1)');
    const mergeText = as('Decoy Person', 'GitHub', 'noreply@github.com', 'merge for decoyclientx (#2)');
    const direct = as('Decoy Person', 'Clean Bot', 'bot@users.noreply.github.com', 'direct');

    const t = readTerms(terms);
    const tree = scanTree(tmp, t, []).findings.list();
    const hist = scanHistory(tmp, t, [], null).findings.list();
    const has = (list, kind, where) => list.some(i => i.kind.startsWith(kind) && i.where.includes(where));
    const checks = [
      ['tree user-path', has(tree, 'user-path', 'path.txt')],
      ['tree escaped user-path', tree.filter(i => i.kind === 'user-path' && i.where === 'path.txt').some(i => i.count === 2)],
      ['tree email', has(tree, 'email', 'mail.txt')],
      ['tree github-token', has(tree, 'github-token', 'secret.txt')],
      ['tree private-key', has(tree, 'private-key', 'secret.txt')],
      ['tree term', has(tree, 'term#1', 'term.txt')],
      ['tree term in a file name', has(tree, 'term#1 (in the name)', 'decoyclientx-notes.md')],
      ['tree sensitive name', has(tree, 'sensitive-name', '.env')],
      ['tree png text', has(tree, 'term#1', 'shot.png (png text)')],
      ['clean file not flagged', !tree.some(i => i.where === 'clean.txt')],
      ['history removed file', has(hist, 'term#1', 'gone.txt')],
      ['history message', hist.some(i => i.kind.startsWith('term#2') && i.where.endsWith('(message)'))],
      ['history identity', has(hist, 'email (identity)', 'commit ')],
      ['history author of a direct commit', has(hist, 'term#2', direct + ' (identity)')],
      ['history author of a merge by GitHub accepted', !has(hist, '', merge)],
      ['history message of a merge by GitHub', has(hist, 'term#1', mergeText + ' (message)')],
      ['history png text', hist.some(i => i.kind === 'term#1' && i.where.endsWith('(png text)'))],
    ];
    // --replace keeps the case and leaves the rest.
    const rep = keepCase('DecoyClientX', 'cliente') === 'Cliente' && keepCase('DECOYCLIENTX', 'cliente') === 'CLIENTE' && keepCase('decoyclientx', 'cliente') === 'cliente';
    checks.push(['replace keeps the case', rep]);
    let failed = 0;
    for (const [name, ok] of checks) { console.log(`${ok ? 'ok  ' : 'FAIL'}  ${name}`); if (!ok) failed++; }
    console.log(failed ? `${failed} decoy check(s) failed` : `all ${checks.length} decoy checks passed`);
    return failed ? 1 : 0;
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

function makePng(key, value) {
  const chunk = (type, data) => {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const crc = Buffer.alloc(4); crc.writeUInt32BE(zlib.crc32(td) >>> 0);
    return Buffer.concat([len, td, crc]);
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(1, 0); ihdr.writeUInt32BE(1, 4); ihdr[8] = 8; ihdr[9] = 0;
  const idat = zlib.deflateSync(Buffer.from([0, 0]));
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr),
    chunk('tEXt', Buffer.from(`${key}\0${value}`, 'latin1')), chunk('IDAT', idat), chunk('IEND', Buffer.alloc(0))]);
}

// ---------------------------------------------------------------- main

function main(argv) {
  const opt = { history: false, range: null, init: false, replace: false, apply: false, self: false, json: false, terms: undefined, noTerms: false, dir: process.cwd() };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--history') { opt.history = true; if (argv[i + 1] && !argv[i + 1].startsWith('--')) opt.range = argv[++i]; }
    else if (a === '--init-terms') opt.init = true;
    else if (a === '--replace') opt.replace = true;
    else if (a === '--apply') opt.apply = true;
    else if (a === '--self-test') opt.self = true;
    else if (a === '--json') opt.json = true;
    else if (a === '--no-terms') opt.noTerms = true;
    else if (a === '--terms') opt.terms = argv[++i];
    else if (a === '--dir') opt.dir = path.resolve(argv[++i]);
    else { console.error(`unknown argument: ${a}`); return 2; }
  }
  if (opt.self) return selfTest();
  const dir = git(opt.dir, ['rev-parse', '--show-toplevel']).trim();
  const termsFile = opt.terms ?? path.resolve(dir, git(dir, ['rev-parse', '--git-path', 'info/public-scan-terms.txt']).trim());
  if (opt.init) return initTerms(dir, termsFile);
  const terms = opt.noTerms ? [] : readTerms(termsFile);
  if (opt.replace) {
    if (!terms.length) { console.error('no terms: run --init-terms and review the file'); return 2; }
    return replace(dir, terms, opt.apply);
  }
  const allow = readAllow(dir);
  const r = opt.history ? scanHistory(dir, terms, allow, opt.range) : scanTree(dir, terms, allow);
  const list = r.findings.list();
  if (opt.json) console.log(JSON.stringify({ terms: terms.length, scanned: r.files ?? r.commits, findings: list }, null, 2));
  else {
    console.log(`${opt.history ? 'commits' : 'files'}: ${r.files ?? r.commits}; private terms: ${terms.length}${terms.length ? '' : ' (generic patterns only)'}`);
    for (const i of list) console.log(`${String(i.count).padStart(5)}  ${i.kind.padEnd(28)} ${i.where}`);
    console.log(list.length ? `${list.length} finding(s)` : 'clean');
  }
  return list.length ? 1 : 0;
}

process.exitCode = main(process.argv.slice(2));
