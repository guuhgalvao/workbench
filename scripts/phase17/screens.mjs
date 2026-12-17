// Phase 17: screenshots of every page of the browser mode (`npm run dev`,
// sample data), in each language and theme.
//
//   node scripts/phase17/screens.mjs [--url U] [--out DIR] [--langs pt-BR,en]
//        [--themes light,dark] [--pages a,b] [--forced] [--readme DIR]
//
// Node 24 (global WebSocket and fetch), no dependency. Drives a headless Edge
// through the DevTools protocol at 1280x820, with the clock, Math.random,
// animations and the caret fixed so two runs give the same pixels.
//
// For each language, theme and page it writes, under <out>/<lang>-<theme>/:
//   <page>.png       the window (1280x820)
//   <page>-full.png  the whole page (the window grows to the content)
// and <out>/overflow.txt: the elements whose text is cut (scrollWidth larger
// than clientWidth without an ellipsis) or that leave their card.
// and <out>/contrast.txt: the WCAG contrast of the token pairs, per theme.
// --forced adds a pass with forced-colors (Windows high contrast) emulated.
// --query "update=new" adds to the address (a state of the sample data), and
// --click "regex" clicks the button with that text before the capture.
// --readme DIR writes the README shots (dashboard, projects, sites, php,
// databases) as DIR/<lang>/<name>-<theme>.png.

import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const args = process.argv.slice(2);
const opt = (name, dflt) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : dflt;
};
const url = opt("url", "http://localhost:1420/");
const out = opt("out", join(process.cwd(), "screens"));
const langs = opt("langs", "pt-BR,en").split(",");
const themes = opt("themes", "light,dark").split(",");
const forced = args.includes("--forced");
const readme = opt("readme", null);
const query = opt("query", "");
const click = opt("click", null);
const port = 9334;
const ALL = [
  "services", "projects", "php", "extensions", "composer", "git", "profile", "node", "pnpm", "yarn", "bun", "deno", "python", "uv", "java",
  "databases", "mysql", "postgresql", "sqlite", "mail", "sites", "domains", "nginx",
  "doctor", "cleanup", "settings", "new-project",
];
const pages = opt("pages", ALL.join(",")).split(",");
const README = { dashboard: "services", projects: "projects", sites: "sites", php: "php", databases: "databases" };

const edges = [
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
];
const edge = edges.find((p) => existsSync(p));
if (!edge) throw new Error("Microsoft Edge not found");

const profile = mkdtempSync(join(tmpdir(), "wb17-edge-"));
const browser = spawn(edge, [
  "--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--hide-scrollbars", "--force-color-profile=srgb",
  "--force-device-scale-factor=1", "--window-size=1280,820", "about:blank",
], { stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let own = null;

// An extension forced by a policy of the PC can open its own tab, which
// leaves ours in the background (and the captures wait forever): close the
// other pages and bring ours to the front before each load.
async function closeOthers() {
  try {
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    for (const t of list) {
      if (t.type === "page" && t.id !== own) await fetch(`http://127.0.0.1:${port}/json/close/${t.id}`);
    }
  } catch {}
  await send("Page.bringToFront");
}

async function target() {
  for (let i = 0; i < 100; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const page = list.find((t) => t.type === "page" && t.url === "about:blank");
      if (page) {
        own = page.id;
        return page.webSocketDebuggerUrl;
      }
    } catch {}
    await sleep(100);
  }
  throw new Error("Edge did not open the DevTools port");
}

const ws = new WebSocket(await target());
await new Promise((r, e) => { ws.onopen = r; ws.onerror = e; });
let next = 0;
const waiting = new Map();
const events = [];
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && waiting.has(msg.id)) {
    const { resolve, reject } = waiting.get(msg.id);
    waiting.delete(msg.id);
    msg.error ? reject(new Error(JSON.stringify(msg.error))) : resolve(msg.result);
  } else if (msg.method) events.push(msg.method);
};
const send = (method, params = {}) => new Promise((resolve, reject) => {
  const id = ++next;
  waiting.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params }));
});
const evaluate = async (expression) =>
  (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.value;

// Runs before the page's own scripts on every load.
const fixed = (page, lang, theme) => `
  window.__WB_START_PAGE = ${JSON.stringify(page)};
  window.__WB_LANG = ${JSON.stringify(lang)};
  window.__WB_THEME = ${JSON.stringify(theme)};
  document.documentElement.dataset.theme = ${JSON.stringify(theme)};
  (() => {
    const T = Date.UTC(2026, 11, 3, 15, 0, 0);
    const D = Date;
    class F extends D { constructor(...a) { a.length ? super(...a) : super(T); } static now() { return T; } }
    window.Date = F;
    let s = 42;
    Math.random = () => { s = (s * 1103515245 + 12345) % 2147483648; return s / 2147483648; };
    document.addEventListener("DOMContentLoaded", () => document.head.appendChild(Object.assign(document.createElement("style"), { id: "wb17-fixed", textContent: ${JSON.stringify(STILL)} })));
  })();
`;

// No motion, no caret and no browser-mode bar in the shots.
const STILL = "*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important}[data-devbar]{display:none!important}";

// Elements whose text is cut, or that leave their card. An ellipsis is a
// choice of the layout (the full text is in the title) and is not counted.
const OVERFLOW = `(() => {
  const found = [];
  const label = (el) => (el.innerText || el.getAttribute("aria-label") || "").replace(/\\s+/g, " ").trim().slice(0, 80);
  for (const el of document.querySelectorAll("main *, nav *, [role=dialog] *")) {
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility === "hidden") continue;
    // The texts only for screen readers are clipped on purpose.
    if (el.closest(".sr-only")) continue;
    const hasText = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
    if (!hasText) continue;
    const cut = el.scrollWidth > el.clientWidth + 1 && cs.textOverflow !== "ellipsis"
      && ["hidden", "clip", "auto", "scroll"].includes(cs.overflowX);
    let leaves = false;
    const card = el.closest(".rounded-control, [role=dialog]");
    if (card && card !== el) {
      const a = el.getBoundingClientRect(), b = card.getBoundingClientRect();
      leaves = a.width > 0 && (a.right > b.right + 1 || a.left < b.left - 1);
    }
    if (cut || leaves) found.push((cut ? "cut" : "leaves") + "\\t" + label(el));
  }
  return found;
})()`;

const overflow = [];

// The WCAG contrast of the token pairs in the theme shown: the texts on the
// layer and on a card (goal 4.5:1), the area icons on the page and on a card
// and the strong control strokes (goal 3:1). The colors are painted on a
// canvas, so any CSS color (oklch, light-dark(), alpha over the page) is
// read back as the sRGB the screen shows.
const CONTRAST = `(() => {
  const cv = document.createElement("canvas");
  cv.width = cv.height = 1;
  const cx = cv.getContext("2d", { willReadFrequently: true });
  const color = (v) => {
    const e = document.createElement("div");
    e.style.color = v;
    document.body.appendChild(e);
    const c = getComputedStyle(e).color;
    e.remove();
    return c;
  };
  const base = getComputedStyle(document.body).backgroundColor;
  const paint = (layers) => {
    cx.clearRect(0, 0, 1, 1);
    cx.fillStyle = "#808080";
    cx.fillRect(0, 0, 1, 1);
    for (const l of [base, ...layers]) { cx.fillStyle = l; cx.fillRect(0, 0, 1, 1); }
    return [...cx.getImageData(0, 0, 1, 1).data].slice(0, 3);
  };
  const lum = (rgb) => {
    const [r, g, b] = rgb.map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
  // The tokens of tokens.css (the --color-* names exist only where Tailwind
  // uses them). An unknown token would read as the inherited color: refuse it.
  const v = (n) => {
    if (!getComputedStyle(document.documentElement).getPropertyValue("--" + n).trim()) throw new Error("no token --" + n);
    return color("var(--" + n + ")");
  };
  const surfaces = { page: [], layer: [v("layer")], card: [v("layer"), v("card")] };
  const rows = [];
  const pair = (fg, on, goal, fgLayers, bgLayers) => {
    const r = ratio(paint(fgLayers), paint(bgLayers));
    rows.push([fg + " on " + on, r.toFixed(2), goal, r >= goal ? "ok" : "LOW"].join("\\t"));
  };
  for (const t of ["fg-1", "fg-2", "fg-3", "accent-fg", "critical", "caution", "success"]) {
    for (const s of ["layer", "card"]) pair(t, s, 4.5, [...surfaces[s], v(t)], surfaces[s]);
  }
  pair("on-accent", "accent", 4.5, [v("accent"), v("on-accent")], [v("accent")]);
  for (const a of ["home", "projects", "php", "node", "python", "java", "data", "mail", "web", "system"]) {
    for (const s of ["page", "card"]) pair("area-" + a, s, 3, [...surfaces[s], v("area-" + a)], surfaces[s]);
  }
  pair("control-strong", "card", 3, [...surfaces.card, v("control-strong")], surfaces.card);
  return rows;
})()`;
const contrast = [];

async function load(page, lang, theme) {
  await closeOthers();
  await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 820, deviceScaleFactor: 1, mobile: false });
  const { identifier } = await send("Page.addScriptToEvaluateOnNewDocument", { source: fixed(page, lang, theme) });
  events.length = 0;
  await send("Page.navigate", { url: query ? `${url}?${query}` : url });
  for (let i = 0; i < 200 && !events.includes("Page.loadEventFired"); i++) await sleep(50);
  await send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
  // Again after the load, in case the page replaced the head.
  await evaluate(`(() => { if (!document.getElementById("wb17-fixed")) document.head.appendChild(Object.assign(document.createElement("style"), { id: "wb17-fixed", textContent: ${JSON.stringify(STILL)} })); return true; })()`);
  // The sample data answers after short timeouts; let the queries settle.
  await sleep(1500);
}

async function capture() {
  await evaluate("document.fonts.ready.then(() => true)");
  // Take shots until two in a row are the same (late paints, icon fonts).
  let data = (await send("Page.captureScreenshot", { format: "png" })).data;
  for (let i = 0; i < 10; i++) {
    await sleep(400);
    const again = (await send("Page.captureScreenshot", { format: "png" })).data;
    if (again === data) break;
    data = again;
  }
  return Buffer.from(data, "base64");
}

async function shoot(dir, name, tag) {
  writeFileSync(join(dir, `${name}.png`), await capture());
  for (const f of await evaluate(OVERFLOW)) overflow.push(`${tag}\t${name}\t${f}`);
  // The whole page: the window grows to the height of the content.
  const extra = await evaluate(
    `(() => { const m = document.querySelector("main"); return m ? m.scrollHeight - m.clientHeight : 0; })()`,
  );
  if (extra > 0) {
    await send("Emulation.setDeviceMetricsOverride", {
      width: 1280, height: Math.min(820 + extra, 12000), deviceScaleFactor: 1, mobile: false,
    });
    await sleep(300);
    writeFileSync(join(dir, `${name}-full.png`), await capture());
    for (const f of await evaluate(OVERFLOW)) overflow.push(`${tag}\t${name}-full\t${f}`);
    await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 820, deviceScaleFactor: 1, mobile: false });
  }
  console.log(`${tag} ${name}`);
}

async function openNewProject() {
  // "Novo projeto" opens from a button of Projetos (data-new-project marks it
  // since phase 17; before that, by its text).
  const ok = await evaluate(`(() => {
    const b = document.querySelector("[data-new-project]")
      || [...document.querySelectorAll("button")].find((x) => /Novo projeto|New project/.test(x.textContent));
    if (b) b.click();
    return !!b;
  })()`);
  if (!ok) throw new Error("button Novo projeto not found");
  await sleep(1500);
}

async function clickButton(text) {
  const ok = await evaluate(`(() => {
    const b = [...document.querySelectorAll("button")].find((x) => new RegExp(${JSON.stringify(text)}).test(x.textContent));
    if (b) b.click();
    return !!b;
  })()`);
  if (!ok) throw new Error(`button ${text} not found`);
  await sleep(800);
}

async function run(variants) {
  for (const { lang, theme, media } of variants) {
    await send("Emulation.setEmulatedMedia", { features: media });
    const tag = `${lang}-${theme}`;
    const dir = join(out, tag);
    mkdirSync(dir, { recursive: true });
    for (const page of pages) {
      if (page === "new-project") {
        await load("projects", lang, theme);
        await openNewProject();
      } else await load(page, lang, theme);
      if (click) await clickButton(click);
      await shoot(dir, page, tag);
      // The tokens are the same in every language: measured once per theme.
      if (lang === langs[0] && theme !== "forced" && page === pages[0]) {
        for (const r of await evaluate(CONTRAST)) contrast.push(`${theme}\t${r}`);
      }
    }
  }
}

try {
  await send("Page.enable");
  await send("Runtime.enable");
  const variants = [];
  for (const lang of langs) for (const theme of themes) {
    variants.push({ lang, theme, media: [{ name: "prefers-color-scheme", value: theme }] });
  }
  if (forced) {
    for (const lang of langs.slice(0, 1)) variants.push({
      lang, theme: "forced",
      media: [{ name: "prefers-color-scheme", value: "dark" }, { name: "forced-colors", value: "active" }],
    });
  }
  await run(variants);
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "overflow.txt"), overflow.join("\n") + (overflow.length ? "\n" : ""));
  console.log(`overflow: ${overflow.length} (overflow.txt)`);
  writeFileSync(join(out, "contrast.txt"), "theme\tpair\tratio\tgoal\tresult\n" + contrast.join("\n") + "\n");
  console.log(`contrast: ${contrast.filter((r) => r.endsWith("LOW")).length} below the goal (contrast.txt)`);

  if (readme) {
    for (const lang of langs) for (const theme of themes) {
      await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: theme }] });
      const dir = join(readme, lang);
      mkdirSync(dir, { recursive: true });
      for (const [name, page] of Object.entries(README)) {
        await load(page, lang, theme);
        writeFileSync(join(dir, `${name}-${theme}.png`), await capture());
        console.log(`readme ${lang} ${name}-${theme}`);
      }
    }
  }
} finally {
  // Edge hands the work to other processes and the launcher can exit: close
  // it through DevTools, then end every process of our profile. A child left
  // behind keeps the DevTools port and the next run cannot start.
  try { await Promise.race([send("Browser.close"), sleep(2000)]); } catch {}
  ws.close();
  spawnSync("taskkill", ["/PID", String(browser.pid), "/T", "/F"], { stdio: "ignore" });
  const leaf = profile.split(/[\\/]/).pop();
  spawnSync("powershell", [
    "-NoProfile", "-Command",
    `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*${leaf}*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`,
  ], { stdio: "ignore" });
  await sleep(500);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
}
