// Phase 16: every string literal of a source tree, one per line, sorted.
// Moving code between files does not change this list, so it shows any
// text (messages, keys, file names, commands) that changed by accident.
//
//   node scripts/phase16/literals.mjs rust <folder>...   (.rs)
//   node scripts/phase16/literals.mjs ts <folder>...     (.ts, .tsx; import and
//                                                         export-from paths left out)
//
// A small tokenizer: comments, char literals and lifetimes (Rust), raw and
// byte strings (Rust), template literals (TS) are skipped or read whole, so
// a quote inside one of them never opens a string.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const [lang, ...roots] = process.argv.slice(2);
const exts = lang === "rust" ? [".rs"] : [".ts", ".tsx"];

function files(dir) {
  const out = [];
  for (const e of readdirSync(dir).sort()) {
    const p = join(dir, e);
    if (statSync(p).isDirectory()) {
      if (!["target", "node_modules", "gen"].includes(e)) out.push(...files(p));
    } else if (exts.some((x) => p.endsWith(x))) out.push(p);
  }
  return out;
}

function rust(t) {
  const lit = [];
  let i = 0;
  const n = t.length;
  while (i < n) {
    const c = t[i];
    if (c === "/" && t[i + 1] === "/") { while (i < n && t[i] !== "\n") i++; continue; }
    if (c === "/" && t[i + 1] === "*") {
      let depth = 1; i += 2;
      while (i < n && depth) {
        if (t[i] === "/" && t[i + 1] === "*") { depth++; i += 2; }
        else if (t[i] === "*" && t[i + 1] === "/") { depth--; i += 2; }
        else i++;
      }
      continue;
    }
    const prevIdent = i > 0 && /[A-Za-z0-9_]/.test(t[i - 1]);
    // raw strings: r"..", r#".."#, br#".."#
    if (!prevIdent && (c === "r" || (c === "b" && t[i + 1] === "r"))) {
      let j = c === "b" ? i + 2 : i + 1;
      let hashes = 0;
      while (t[j] === "#") { hashes++; j++; }
      if (t[j] === '"') {
        const close = '"' + "#".repeat(hashes);
        const end = t.indexOf(close, j + 1);
        lit.push(t.slice(j + 1, end));
        i = end + close.length;
        continue;
      }
    }
    if (c === "'") {
      // char literal or lifetime
      if (t[i + 1] === "\\") {
        const end = t.indexOf("'", i + 2 + (t[i + 2] === "'" ? 1 : 0));
        i = end + 1; continue;
      }
      if (t[i + 2] === "'") { i += 3; continue; }
      // multi-byte char (non-ASCII) or lifetime ('a)
      const cp = t.codePointAt(i + 1);
      const len = cp > 0xffff ? 2 : 1;
      if (t[i + 1 + len] === "'") { i += 2 + len; continue; }
      i++; continue; // lifetime
    }
    if (c === '"') {
      let j = i + 1, s = "";
      while (j < n && t[j] !== '"') { if (t[j] === "\\") { s += t[j] + t[j + 1]; j += 2; } else s += t[j++]; }
      lit.push(s);
      i = j + 1; continue;
    }
    i++;
  }
  return lit;
}

function ts(t) {
  const lit = [];
  let i = 0;
  const n = t.length;
  const before = (k) => t.slice(Math.max(0, k - 40), k);
  while (i < n) {
    const c = t[i];
    if (c === "/" && t[i + 1] === "/") { while (i < n && t[i] !== "\n") i++; continue; }
    if (c === "/" && t[i + 1] === "*") { const e = t.indexOf("*/", i + 2); i = e + 2; continue; }
    if (c === '"' || c === "'" || c === "`") {
      let j = i + 1, s = "";
      while (j < n && t[j] !== c) { if (t[j] === "\\") { s += t[j] + t[j + 1]; j += 2; } else s += t[j++]; }
      const isImport = /(\bfrom\s*|\bimport\s*\(?\s*)$/.test(before(i));
      if (c !== "`" && !isImport) lit.push(s);
      i = j + 1; continue;
    }
    i++;
  }
  return lit;
}

const all = [];
for (const r of roots) for (const f of files(r)) {
  const t = readFileSync(f, "utf8").replace(/\r\n/g, "\n");
  all.push(...(lang === "rust" ? rust(t) : ts(t)));
}
all.sort();
process.stdout.write(all.map((s) => s.replace(/\n/g, "\\n")).join("\n") + "\n");
