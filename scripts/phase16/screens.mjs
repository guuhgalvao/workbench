// Phase 16: screenshots of every page of the browser mode (`npm run dev`,
// sample data), to compare before and after the reorganization.
//
//   node scripts/phase16/screens.mjs [url] [out-dir]
//
// Node 24 (global WebSocket and fetch), no dependency. Drives a headless Edge
// through the DevTools protocol, at 1280x820 in the light theme, with the
// clock, Math.random, animations and the caret fixed so two runs give the
// same pixels. The Vite dev server must be running on the url.

import { spawn } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const url = process.argv[2] ?? "http://localhost:1420/";
const out = process.argv[3] ?? join(process.cwd(), "screens");
const port = 9333;
const pages = [
  "services", "projects", "php", "extensions", "node", "pnpm", "python", "uv",
  "databases", "mysql", "postgresql", "mail", "sites", "domains", "nginx",
  "profile", "doctor", "cleanup", "settings",
];

const edges = [
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
];
const edge = edges.find((p) => existsSync(p));
if (!edge) throw new Error("Microsoft Edge not found");

const profile = mkdtempSync(join(tmpdir(), "wb16-edge-"));
const browser = spawn(edge, [
  "--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  "--no-first-run", "--hide-scrollbars", "--force-color-profile=srgb",
  "--force-device-scale-factor=1", "--window-size=1280,820", "about:blank",
], { stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function target() {
  for (let i = 0; i < 100; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const page = list.find((t) => t.type === "page");
      if (page) return page.webSocketDebuggerUrl;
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

// Runs before the page's own scripts on every load.
const fixed = (page) => `
  window.__WB_START_PAGE = ${JSON.stringify(page)};
  (() => {
    const T = Date.UTC(2026, 11, 3, 15, 0, 0);
    const D = Date;
    class F extends D { constructor(...a) { a.length ? super(...a) : super(T); } static now() { return T; } }
    window.Date = F;
    let s = 42;
    Math.random = () => { s = (s * 1103515245 + 12345) % 2147483648; return s / 2147483648; };
    document.addEventListener("DOMContentLoaded", () => {
      const st = document.createElement("style");
      st.textContent = "*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important}";
      document.head.appendChild(st);
    });
  })();
`;

await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 820, deviceScaleFactor: 1, mobile: false });
await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
mkdirSync(out, { recursive: true });

async function load(page) {
  const { identifier } = await send("Page.addScriptToEvaluateOnNewDocument", { source: fixed(page) });
  events.length = 0;
  await send("Page.navigate", { url });
  for (let i = 0; i < 200 && !events.includes("Page.loadEventFired"); i++) await sleep(50);
  await send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
  // The sample data answers after short timeouts; let the queries settle.
  await sleep(1500);
}

async function shot(name) {
  await send("Runtime.evaluate", { expression: "document.fonts.ready", awaitPromise: true });
  // Take shots until two in a row are the same (late paints, icon fonts).
  let data = (await send("Page.captureScreenshot", { format: "png" })).data;
  for (let i = 0; i < 10; i++) {
    await sleep(400);
    const again = (await send("Page.captureScreenshot", { format: "png" })).data;
    if (again === data) break;
    data = again;
  }
  writeFileSync(join(out, `${name}.png`), Buffer.from(data, "base64"));
  console.log(name);
}

try {
  for (const page of pages) {
    await load(page);
    await shot(page);
  }
  // "Novo projeto" is not in the navigation: it opens from Projetos.
  await load("projects");
  const clicked = await send("Runtime.evaluate", {
    expression: `(() => { const b = [...document.querySelectorAll("button")].find((x) => x.textContent.includes("Novo projeto")); if (b) b.click(); return !!b; })()`,
    returnByValue: true,
  });
  if (!clicked.result.value) throw new Error("button Novo projeto not found");
  await sleep(1500);
  await shot("new-project");
} finally {
  ws.close();
  browser.kill();
  await sleep(500);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
}
