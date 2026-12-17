// Phase 17: the texts of the interface, before and after the catalogs.
//
//   node scripts/phase17/texts.mjs extract [out.json]
//       Every visible-looking text of the front (src/, without the mocks and
//       src/dev, the sheets of the browser mode that never reach the app)
//       and of the app (src-tauri/src), with the file and the line.
//   node scripts/phase17/texts.mjs check
//       The texts still outside the catalogs (src/locales) and outside
//       scripts/phase17/allow.txt. Exit code 1 when there is any.
//   node scripts/phase17/texts.mjs compare <before.json>
//       Every pt-BR text of <before.json> must be in the pt-BR catalog, or
//       listed in scripts/phase17/changes.txt. Exit code 1 otherwise.
//   node scripts/phase17/texts.mjs parity
//       Every language has the keys, the {{parameters}} and the plural forms
//       of pt-BR (pt-BR and en complete; the others report their coverage).
//
// Node 24, no dependency. The front is read by the oxc parser that ships
// with Vite (rolldown); the Rust files by a small tokenizer.

import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "..", "..");
const { parseAst } = await import(
  pathToFileURL(join(repo, "node_modules", "rolldown", "dist", "parse-ast-index.mjs")).href
);

const rel = (p) => relative(repo, p).replace(/\\/g, "/");

function files(dir, exts) {
  const out = [];
  for (const e of readdirSync(dir).sort()) {
    const p = join(dir, e);
    if (statSync(p).isDirectory()) {
      if (!["target", "node_modules", "gen", "locales"].includes(e)) out.push(...files(p, exts));
    } else if (exts.some((x) => p.endsWith(x))) out.push(p);
  }
  return out;
}

// ---------------------------------------------------------------------------
// What looks like a text for people (and not a code, a class or a path).

const CLASS_TOKEN = /^!?-?[a-z0-9]+([:\-/.[\]%#_()=&>,*@]+[a-z0-9\])%*]*)*$/;

export function visible(raw) {
  const s = raw.replace(/\{\}/g, " ").replace(/\s+/g, " ").trim();
  if (!/[A-Za-zÀ-ÿ]/.test(s)) return false;
  if (/[À-ÿ]/.test(s)) return true;
  const tokens = s.split(" ");
  if (tokens.length > 1) {
    // a list of CSS classes
    if (tokens.every((t) => CLASS_TOKEN.test(t)) && tokens.some((t) => /[-:]/.test(t))) return false;
    return tokens.some((t) => /[A-Za-z]{2,}/.test(t));
  }
  if (/[…:?!]$/.test(s) && /[A-Za-z]{2,}/.test(s)) return true;
  return /^[A-Z][a-z]+/.test(s);
}

// ---------------------------------------------------------------------------
// Front: the oxc AST.

const SKIP_ATTRS = new Set([
  "className", "class", "key", "id", "type", "role", "href", "src", "glyph", "variant", "size",
  "htmlFor", "name", "value", "defaultValue", "autoComplete", "inputMode", "side", "align",
  "viewBox", "d", "fill", "stroke", "xmlns", "status", "area", "page", "lang", "dir", "accept",
  "spellCheck", "tabIndex", "method", "target", "rel", "mode", "kind", "engine", "tool",
]);
const SKIP_CALLS = new Set([
  "cn", "clsx", "twMerge", "cva", "call", "on", "invoke", "emit", "listen", "useQuery",
  "invalidateQueries", "querySelector", "querySelectorAll", "getElementById", "addEventListener",
  "removeEventListener", "setAttribute", "getAttribute", "require", "Error", "startsWith",
  "endsWith", "includes", "split", "join", "replace", "replaceAll", "match", "test", "localeCompare",
  "toLocaleString", "Intl", "NumberFormat", "DateTimeFormat", "matchMedia", "fetch",
]);

function calleeName(c) {
  if (!c) return "";
  if (c.type === "Identifier") return c.name;
  if (c.type === "MemberExpression" || c.type === "StaticMemberExpression") return c.property?.name ?? "";
  return "";
}

function lineOf(text, offsets) {
  return (pos) => {
    let lo = 0, hi = offsets.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (offsets[mid] <= pos) lo = mid; else hi = mid - 1;
    }
    return lo + 1;
  };
}

function frontTexts(file) {
  const text = readFileSync(file, "utf8").replace(/\r\n/g, "\n");
  const offsets = [0];
  for (let i = 0; i < text.length; i++) if (text[i] === "\n") offsets.push(i + 1);
  const line = lineOf(text, offsets);
  const ast = parseAst(text, { lang: file.endsWith(".tsx") ? "tsx" : "ts" });
  const out = [];
  const add = (node, s, ctx) => {
    const t = s.replace(/\s+/g, " ").trim();
    if (t && visible(t)) out.push({ file: rel(file), line: line(node.start), text: t, ctx });
  };

  function walk(node, parent, skip) {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) { for (const n of node) walk(n, parent, skip); return; }
    const type = node.type;
    if (typeof type !== "string") return;
    // Types are never shown.
    if (type.startsWith("TS") && !["TSAsExpression", "TSSatisfiesExpression", "TSNonNullExpression"].includes(type)) return;
    if (["ImportDeclaration", "ExportAllDeclaration", "ImportExpression"].includes(type)) return;
    if (type === "ExportNamedDeclaration" && node.source) return;
    if (type === "SwitchCase") { walk(node.consequent, node, skip); return; }
    if (type === "BinaryExpression" && ["===", "!==", "==", "!="].includes(node.operator)) return;
    if (type === "JSXAttribute") {
      const name = node.name?.name?.name ?? node.name?.name ?? "";
      if (SKIP_ATTRS.has(name) || String(name).startsWith("data-") || name === "aria-hidden") return;
      walk(node.value, node, skip);
      return;
    }
    if (type === "CallExpression" || type === "NewExpression") {
      const name = calleeName(node.callee);
      walk(node.callee, node, skip);
      if (SKIP_CALLS.has(name)) return;
      walk(node.arguments, node, skip);
      return;
    }
    if (type === "Property" || type === "ObjectProperty") {
      if (node.computed) walk(node.key, node, skip);
      walk(node.value, node, skip);
      return;
    }
    if ((type === "MemberExpression" || type === "ComputedMemberExpression") && node.computed) {
      walk(node.object, node, skip);
      return;
    }
    if (type === "JSXText") { add(node, node.value, "jsx"); return; }
    if (type === "Literal" && typeof node.value === "string") {
      const ctx = parent?.type === "JSXAttribute" ? `attr:${parent.name?.name ?? ""}` : "string";
      add(node, node.value, ctx);
      return;
    }
    if (type === "TemplateLiteral") {
      add(node, node.quasis.map((q) => q.value.cooked ?? q.value.raw).join("{}"), "template");
      walk(node.expressions, node, skip);
      return;
    }
    for (const k of Object.keys(node)) {
      if (k === "type" || k === "start" || k === "end" || k === "range" || k === "loc") continue;
      const v = node[k];
      if (v && typeof v === "object") walk(v, node, skip);
    }
  }
  walk(ast.body, null, false);
  return out;
}

// ---------------------------------------------------------------------------
// App: a Rust tokenizer with line numbers.

const RUST_SKIP_LINE = /(\b(log|debug|trace|eprintln|println|writeln|info|warn|panic|unreachable|assert\w*|include_str|include_bytes|env|concat|expect)!\s*\()|(#\[)|(\.expect\()|(\blog_line\()|(\bwlog\()/;

function rustTexts(file) {
  const t = readFileSync(file, "utf8").replace(/\r\n/g, "\n");
  const lines = t.split("\n");
  const out = [];
  let i = 0, line = 1;
  const n = t.length;
  let inTests = false;
  const push = (s, at) => {
    const l = lines[at - 1] ?? "";
    if (RUST_SKIP_LINE.test(l)) return;
    const norm = s.replace(/\{[^{}]*\}/g, "{}").replace(/\\n/g, " ").replace(/\s+/g, " ").trim();
    if (norm && visible(norm)) out.push({ file: rel(file), line: at, text: norm, ctx: "rust" });
  };
  while (i < n) {
    const c = t[i];
    if (c === "\n") { line++; i++; continue; }
    if (!inTests && t.startsWith("#[cfg(test)]", i)) inTests = true;
    if (inTests) { i++; continue; }
    if (c === "/" && t[i + 1] === "/") { while (i < n && t[i] !== "\n") i++; continue; }
    if (c === "/" && t[i + 1] === "*") {
      let depth = 1; i += 2;
      while (i < n && depth) {
        if (t[i] === "\n") line++;
        if (t[i] === "/" && t[i + 1] === "*") { depth++; i += 2; }
        else if (t[i] === "*" && t[i + 1] === "/") { depth--; i += 2; }
        else i++;
      }
      continue;
    }
    const prevIdent = i > 0 && /[A-Za-z0-9_]/.test(t[i - 1]);
    if (!prevIdent && (c === "r" || (c === "b" && t[i + 1] === "r"))) {
      let j = c === "b" ? i + 2 : i + 1;
      let hashes = 0;
      while (t[j] === "#") { hashes++; j++; }
      if (t[j] === '"') {
        const close = '"' + "#".repeat(hashes);
        const end = t.indexOf(close, j + 1);
        const s = t.slice(j + 1, end);
        push(s, line);
        line += (s.match(/\n/g) ?? []).length;
        i = end + close.length;
        continue;
      }
    }
    if (c === "'") {
      if (t[i + 1] === "\\") { const end = t.indexOf("'", i + 2 + (t[i + 2] === "'" ? 1 : 0)); i = end + 1; continue; }
      if (t[i + 2] === "'") { i += 3; continue; }
      const cp = t.codePointAt(i + 1);
      const len = cp > 0xffff ? 2 : 1;
      if (t[i + 1 + len] === "'") { i += 2 + len; continue; }
      i++; continue;
    }
    if (c === '"') {
      const at = line;
      let j = i + 1, s = "";
      while (j < n && t[j] !== '"') {
        if (t[j] === "\\") {
          if (t[j + 1] === "\n") { line++; j += 2; while (/\s/.test(t[j])) { if (t[j] === "\n") line++; j++; } continue; }
          s += t[j] + t[j + 1]; j += 2;
        } else { if (t[j] === "\n") line++; s += t[j++]; }
      }
      push(s, at);
      i = j + 1; continue;
    }
    i++;
  }
  return out;
}

// ---------------------------------------------------------------------------

function extract() {
  const front = files(join(repo, "src"), [".ts", ".tsx"]).filter(
    (f) => !/[\\/]mock\.ts$/.test(f) && !/[\\/]src[\\/]dev[\\/]/.test(f),
  );
  const app = files(join(repo, "src-tauri", "src"), [".rs"]);
  const all = [...front.flatMap(frontTexts), ...app.flatMap(rustTexts)];
  all.sort((a, b) => (a.file + String(a.line).padStart(5, "0")).localeCompare(b.file + String(b.line).padStart(5, "0")));
  return all;
}

const norm = (s) =>
  s.replace(/\{\{\s*\w+\s*\}\}/g, "{}").replace(/<\/?\w+>/g, " ").replace(/\s+/g, " ").trim().toLowerCase();

function readList(name) {
  const p = join(here, name);
  if (!existsSync(p)) return [];
  return readFileSync(p, "utf8").replace(/\r\n/g, "\n").split("\n")
    .map((l) => l.trim()).filter((l) => l && !l.startsWith("#"))
    // A text that starts with "#" is written "\#" (a comment otherwise).
    .map((l) => l.replace(/^\\#/, "#"));
}

function flatten(obj, prefix = "", out = {}) {
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === "object") flatten(v, key, out);
    else out[key] = String(v);
  }
  return out;
}

function catalog(lang) {
  const dir = join(repo, "src", "locales", lang);
  if (!existsSync(dir)) return null;
  const out = {};
  for (const f of readdirSync(dir).filter((x) => x.endsWith(".json")).sort()) {
    flatten(JSON.parse(readFileSync(join(dir, f), "utf8")), f.replace(/\.json$/, ""), out);
  }
  return out;
}

const PLURAL = /_(zero|one|two|few|many|other)$/;
const params = (s) => [...s.matchAll(/\{\{\s*(\w+)\s*\}\}/g)].map((m) => m[1]).sort().join(",");

const [mode, arg] = process.argv.slice(2);
if (mode === "extract") {
  const all = extract();
  const json = JSON.stringify(all, null, 1) + "\n";
  if (arg) writeFileSync(arg, json); else process.stdout.write(json);
  console.error(`${all.length} texts in ${new Set(all.map((x) => x.file)).size} files`);
} else if (mode === "check") {
  const allow = readList("allow.txt");
  const allowed = (t) => allow.some((a) => (a.startsWith("re:") ? new RegExp(a.slice(3)).test(t) : a === t));
  const left = extract().filter((x) => !allowed(x.text));
  for (const x of left) console.log(`${x.file}:${x.line}\t${x.ctx}\t${x.text}`);
  console.error(`${left.length} texts outside the catalogs`);
  process.exit(left.length ? 1 : 0);
} else if (mode === "compare") {
  if (!arg) throw new Error("usage: compare <before.json>");
  const before = JSON.parse(readFileSync(arg, "utf8"));
  const pt = catalog("pt-BR") ?? {};
  const values = Object.values(pt).map(norm);
  const changed = new Set(readList("changes.txt").map((l) => norm(l.split(" -> ")[0])));
  const missing = [];
  const seen = new Set();
  // The Rust texts of before kept the escapes of the source (`bin\\php`),
  // except the raw strings (`r"etc\ssl"`) and `\n`, which became a space
  // (`bin\\node` became `bin\ ode`). A text matches in either form: as it
  // was, or read as the compiler reads it.
  const unescapeRust = (s) =>
    s.replace(/\\ /g, "\\\\n").replace(/\\(.)/g, (_, c) => ({ n: "\n", r: "\r", t: "\t", 0: "\0" })[c] ?? c);
  for (const b of before) {
    const n = norm(b.text);
    const read = b.file.endsWith(".rs") ? norm(unescapeRust(b.text)) : n;
    if (seen.has(n)) continue;
    seen.add(n);
    if (changed.has(n) || changed.has(read)) continue;
    if (values.some((v) => v.includes(n) || v.includes(read))) continue;
    missing.push(b);
  }
  for (const m of missing) console.log(`${m.file}:${m.line}\t${m.text}`);
  console.error(`${seen.size} distinct texts before, ${missing.length} not in the pt-BR catalog nor in changes.txt`);
  process.exit(missing.length ? 1 : 0);
} else if (mode === "parity") {
  const pt = catalog("pt-BR");
  if (!pt) { console.error("no src/locales/pt-BR"); process.exit(1); }
  const base = (k) => k.replace(PLURAL, "");
  const baseKeys = new Set(Object.keys(pt).map(base));
  let bad = 0;
  for (const lang of readdirSync(join(repo, "src", "locales")).sort()) {
    if (lang === "pt-BR") continue;
    const c = catalog(lang);
    const complete = lang === "en";
    const keys = new Set(Object.keys(c).map(base));
    const missing = [...baseKeys].filter((k) => !keys.has(k));
    const extra = [...keys].filter((k) => !baseKeys.has(k));
    const problems = [];
    for (const k of extra) problems.push(`extra key ${k}`);
    if (complete) for (const k of missing) problems.push(`missing key ${k}`);
    // the same parameters, and the plural forms that the language needs
    const rules = new Intl.PluralRules(lang).resolvedOptions().pluralCategories;
    for (const k of baseKeys) {
      if (!keys.has(k)) continue;
      const ptForms = Object.keys(pt).filter((x) => base(x) === k);
      const forms = Object.keys(c).filter((x) => base(x) === k);
      const want = new Set(ptForms.flatMap((x) => [pt[x]]).map(params));
      for (const f of forms) {
        const p = params(c[f]);
        if (!want.has(p)) problems.push(`${f}: parameters {${p}} differ from pt-BR {${[...want].join(" | ")}}`);
      }
      if (ptForms.some((x) => PLURAL.test(x))) {
        for (const cat of rules) if (!forms.includes(`${k}_${cat}`)) problems.push(`${k}: no _${cat} form`);
      }
    }
    const coverage = Math.round((100 * (baseKeys.size - missing.length)) / baseKeys.size);
    console.log(`${lang}: ${coverage}% of ${baseKeys.size} keys, ${problems.length} problems`);
    for (const p of problems) console.log(`  ${p}`);
    if (complete && problems.length) bad++;
    if (!complete && problems.some((p) => !p.startsWith("missing"))) bad++;
  }
  process.exit(bad ? 1 : 0);
} else {
  console.error("usage: texts.mjs extract [out.json] | check | compare <before.json> | parity");
  process.exit(2);
}
