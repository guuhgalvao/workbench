// Sample data for `npm run dev` in a plain browser (no Tauri). Only loaded in
// development; never part of the app build. The state more than one area
// uses lives here; each feature's mock.ts answers its own commands.
import type {
  AppSettings,
  CatalogEntry,
  CatalogView,
  Job,
  PackageManagerId,
  Snapshot,
  Tool,
  ToolCatalogView,
  ToolEntry,
  ToolSnapshot,
  ToolUpdatePlan,
  UpdatePlan,
} from "./api";
import type { ExternalService, ServiceStatus } from "../features/dashboard/api";
import type { ProjectView } from "../features/node/api";
import type { Site } from "../features/web/api";
import { FEATURES } from "./features";

export const root = "C:\\workbench";
/** `?state=empty`: a root with nothing installed (the screenshots of phase 23). */
export const emptyRoot = typeof location !== "undefined" && new URLSearchParams(location.search).get("state") === "empty";
// Phase 25: `?off=java,share` turns areas off (Settings > Tools in use).
export const featuresOff = new Set(
  (typeof location !== "undefined" && new URLSearchParams(location.search).get("off")?.split(",")) || [],
);
const builds = [
  ["php-8.5.12-1-nts-Win32-vs17-x64", "8.5.12-1", "vs17"],
  ["php-8.4.27-1-nts-Win32-vs17-x64", "8.4.27-1", "vs17"],
  ["php-8.3.36-1-nts-Win32-vs16-x64", "8.3.36-1", "vs16"],
  ["php-8.2.35-1-nts-Win32-vs16-x64", "8.2.35-1", "vs16"],
  ["php-8.0.30-nts-Win32-vs16-x64", "8.0.30", "vs16"],
  ["php-7.4.33-nts-Win32-vc15-x64", "7.4.33", "vc15"],
] as const;
export const names: ReadonlyArray<(typeof builds)[number]> = emptyRoot ? [] : builds;

export let active = (names[1]?.[0] ?? "") as string;
export let userPathOk = false;
export function setUserPathOk(v: boolean) {
  userPathOk = v;
}
// Node and pnpm (phase 7), MySQL and Mailpit (phase 8).
type ToolMock = {
  installed: string[];
  active: string;
  folder: (v: string) => string;
  url: (v: string) => string;
  file: (v: string) => string;
  channel: "lts" | "release";
  size: number | null;
  releases: { v: string; d: string; lts: string | null; sec: boolean }[];
};

const tools: Record<Tool, ToolMock> = {
  node: {
    installed: ["26.13.1", "24.22.3", "16.20.2"],
    active: "24.22.3",
    folder: (v) => `node-v${v}-win-x64`,
    url: (v) => `https://nodejs.org/dist/v${v}/node-v${v}-win-x64.zip`,
    file: (v) => `node-v${v}-win-x64.zip`,
    channel: "lts",
    size: null,
    releases: [
      ["26.13.1", "2026-11-10", "Lithium", true],
      ["26.13.0", "2026-10-28", "Lithium", false],
      ["24.22.3", "2026-11-10", "Krypton", true],
      ["24.22.2", "2026-10-21", "Krypton", false],
      ["24.16.0", "2026-05-21", "Krypton", false],
      ["22.23.5", "2026-11-11", "Jod", true],
      ["20.20.2", "2026-03-24", "Iron", false],
      ["16.20.2", "2023-08-08", "Gallium", true],
    ].map(([v, d, lts, sec]) => ({ v: v as string, d: d as string, lts: lts as string, sec: sec as boolean })),
  },
  pnpm: {
    installed: ["12.22.0"],
    active: "12.22.0",
    folder: (v) => `pnpm-${v}-win-x64`,
    url: (v) => `https://github.com/pnpm/pnpm/releases/download/v${v}/pnpm-win32-x64.zip`,
    file: (v) => `${v}/pnpm-win32-x64.zip`,
    channel: "release",
    size: 28_100_000,
    releases: [
      { v: "12.22.0", d: "2026-11-17", lts: null, sec: false },
      { v: "12.21.0", d: "2026-11-13", lts: null, sec: false },
      { v: "11.28.13", d: "2026-11-17", lts: null, sec: false },
    ],
  },
  mysql: {
    installed: ["8.4.13.1"],
    active: "8.4.13.1",
    folder: (v) => `mysql-${v}-winx64`,
    url: (v) => `https://cdn.mysql.com/Downloads/MySQL-8.4/mysql-${v}-winx64.zip`,
    file: (v) => `${v}/mysql-${v}-winx64.zip`,
    channel: "lts",
    size: 281_355_352,
    releases: [
      { v: "8.4.13.1", d: "", lts: "8.4 LTS", sec: false },
      { v: "8.4.13", d: "", lts: "8.4 LTS", sec: false },
      { v: "8.4.11", d: "", lts: "8.4 LTS", sec: false },
      { v: "8.4.3", d: "2024-09-17", lts: "8.4 LTS", sec: false },
    ],
  },
  mailpit: {
    installed: ["1.34.0"],
    active: "1.34.0",
    folder: (v) => `mailpit-${v}-win-x64`,
    url: (v) => `https://github.com/axllent/mailpit/releases/download/v${v}/mailpit-windows-amd64.zip`,
    file: (v) => `${v}/mailpit-windows-amd64.zip`,
    channel: "release",
    size: 11_288_840,
    releases: [
      { v: "1.34.0", d: "2026-11-17", lts: null, sec: false },
      { v: "1.33.1", d: "2026-11-07", lts: null, sec: false },
    ],
  },
  nginx: {
    installed: ["1.30.8"],
    active: "1.30.8",
    folder: (v) => `nginx-${v}`,
    url: (v) => `https://nginx.org/download/nginx-${v}.zip`,
    file: (v) => `nginx-${v}.zip`,
    channel: "release",
    size: 2_775_867,
    releases: [
      { v: "1.31.10", d: "2026-11-23", lts: null, sec: false },
      { v: "1.30.8", d: "2026-11-19", lts: null, sec: false },
      { v: "1.28.3", d: "2026-02-05", lts: null, sec: false },
    ],
  },
  postgresql: {
    installed: ["18.7"],
    active: "18.7",
    folder: (v) => `postgresql-${v}-windows-x64`,
    url: (v) => `https://get.enterprisedb.com/postgresql/postgresql-${v}-2-windows-x64-binaries.zip`,
    file: (v) => `postgresql-${v}-2-windows-x64-binaries.zip`,
    channel: "release",
    size: null,
    releases: [
      { v: "19.0", d: "", lts: null, sec: false },
      { v: "18.7", d: "", lts: null, sec: false },
      { v: "17.12", d: "", lts: null, sec: false },
    ],
  },
  cloudflared: {
    installed: ["2026.11.2"],
    active: "2026.11.2",
    folder: (v) => `cloudflared-${v}-win-x64`,
    url: (v) => `https://github.com/cloudflare/cloudflared/releases/download/${v}/cloudflared-windows-amd64.exe`,
    file: (v) => `${v}/cloudflared-windows-amd64.exe`,
    channel: "release",
    size: 55_470_800,
    releases: [
      { v: "2026.11.2", d: "2026-11-23", lts: null, sec: false },
      { v: "2026.11.1", d: "2026-11-12", lts: null, sec: false },
    ],
  },
  // Phase 14.
  python: {
    installed: ["3.13.18", "3.12.16"],
    active: "3.13.18",
    folder: (v) => `python-${v}-win-x64`,
    url: (v) =>
      `https://github.com/astral-sh/python-build-standalone/releases/download/20261201/cpython-${v}%2B20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz`,
    file: (v) => `20261201/cpython-${v}+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz`,
    channel: "release",
    size: null,
    releases: [
      { v: "3.14.10", d: "2026-12-01", lts: null, sec: false },
      { v: "3.13.18", d: "2026-12-01", lts: null, sec: false },
      { v: "3.12.16", d: "2026-12-01", lts: null, sec: false },
      { v: "3.11.18", d: "2026-12-01", lts: null, sec: false },
      { v: "3.10.21", d: "2026-12-01", lts: null, sec: false },
    ],
  },
  uv: {
    installed: ["0.13.12"],
    active: "0.13.12",
    folder: (v) => `uv-${v}-win-x64`,
    url: (v) => `https://github.com/astral-sh/uv/releases/download/${v}/uv-x86_64-pc-windows-msvc.zip`,
    file: (v) => `${v}/uv-x86_64-pc-windows-msvc.zip`,
    channel: "release",
    size: 15_400_000,
    releases: [
      { v: "0.13.12", d: "2026-11-27", lts: null, sec: false },
      { v: "0.13.11", d: "2026-11-20", lts: null, sec: false },
    ],
  },
  // Phase 19.
  yarn: {
    installed: ["1.22.22", "4.19.0"],
    active: "1.22.22",
    folder: (v) => `yarn-${v}`,
    url: (v) => `https://registry.npmjs.org/${v.startsWith("1.") ? "yarn/-/yarn" : "@yarnpkg/cli-dist/-/cli-dist"}-${v}.tgz`,
    file: (v) => `yarn/${v}.tgz`,
    channel: "release",
    size: 5_400_000,
    releases: [
      { v: "4.19.0", d: "2026-11-21", lts: null, sec: false },
      { v: "3.8.7", d: "2024-12-04", lts: null, sec: false },
      { v: "2.4.2", d: "2021-06-03", lts: null, sec: false },
      { v: "1.22.22", d: "2024-03-09", lts: null, sec: false },
    ],
  },
  bun: {
    installed: ["1.4.5"],
    active: "1.4.5",
    folder: (v) => `bun-${v}-win-x64`,
    url: (v) => `https://github.com/oven-sh/bun/releases/download/bun-v${v}/bun-windows-x64.zip`,
    file: (v) => `bun-v${v}/bun-windows-x64.zip`,
    channel: "release",
    size: 41_000_000,
    releases: [
      { v: "1.4.5", d: "2026-12-03", lts: null, sec: false },
      { v: "1.3.14", d: "2026-11-12", lts: null, sec: false },
    ],
  },
  deno: {
    installed: ["2.9.9"],
    active: "2.9.9",
    folder: (v) => `deno-${v}-win-x64`,
    url: (v) => `https://github.com/denoland/deno/releases/download/v${v}/deno-x86_64-pc-windows-msvc.zip`,
    file: (v) => `v${v}/deno-x86_64-pc-windows-msvc.zip`,
    channel: "release",
    size: 38_000_000,
    releases: [
      { v: "2.9.9", d: "2026-12-05", lts: null, sec: false },
      { v: "2.8.4", d: "2026-11-02", lts: null, sec: false },
    ],
  },
  // Phase 20.
  java: {
    installed: ["21.0.13.1", "17.0.21.1"],
    active: "21.0.13.1",
    folder: (v) => `jdk-${v}-win-x64`,
    url: (v) => `https://github.com/adoptium/temurin${v.split(".")[0]}-binaries/releases/download/jdk-${v}/OpenJDK${v.split(".")[0]}U-jdk_x64_windows_hotspot.zip`,
    file: (v) => `java/OpenJDK${v.split(".")[0]}U-jdk_x64_windows_hotspot_${v}.zip`,
    channel: "lts",
    size: 205_000_000,
    releases: [
      { v: "25.0.5.1", d: "2026-11-18", lts: "LTS", sec: false },
      { v: "21.0.13.1", d: "2026-11-18", lts: "LTS", sec: false },
      { v: "17.0.21.1", d: "2026-11-18", lts: "LTS", sec: false },
    ],
  },
  // Phase 18.
  composer: {
    installed: ["2.11.0"],
    active: "2.11.0",
    folder: (v) => `composer-${v}`,
    url: (v) => `https://getcomposer.org/download/${v}/composer.phar`,
    file: (v) => `composer/${v}/composer.phar`,
    channel: "release",
    size: 3_100_000,
    releases: [
      { v: "2.11.3", d: "", lts: null, sec: false },
      { v: "2.11.0", d: "", lts: null, sec: false },
      { v: "2.2.33", d: "", lts: "2.2", sec: false },
    ],
  },
  // Phase 21.
  sqlite: {
    installed: ["3.55.0"],
    active: "3.55.0",
    folder: (v) => `sqlite-${v}-win-x64`,
    url: (v) => `https://www.sqlite.org/2026/sqlite-tools-win-x64-${v.replace(/\.(\d+)\.(\d+)/, (_, a, b) => a.padStart(2, "0") + b.padStart(2, "0"))}00.zip`,
    file: (v) => `sqlite/sqlite-tools-win-x64-${v}.zip`,
    channel: "release",
    size: 4_676_892,
    releases: [{ v: "3.55.0", d: "", lts: null, sec: false }],
  },
  // One version only; the newest one is a newer release than the installed one.
  git: {
    installed: ["2.56.0.3"],
    active: "2.56.0.3",
    folder: (v) => `git-${v}-win-x64`,
    url: (v) => `https://github.com/git-for-windows/git/releases/download/v${v}/PortableGit-${v}-64-bit.7z.exe`,
    file: (v) => `${v}/PortableGit-${v}-64-bit.7z.exe`,
    channel: "release",
    size: 69_576_064,
    releases: [{ v: "2.56.1.2", d: "2026-11-30", lts: null, sec: false }],
  },
};

const versionOf = (_tool: Tool, name: string) =>
  name.replace(/^node-v|^pnpm-|^mysql-|^mailpit-|^nginx-|^python-|^uv-|^composer-|^git-|^yarn-|^bun-|^deno-|^sqlite-|^jdk-/, "").replace(/-win-x64$|-winx64$/, "");

function toolSnap(tool: Tool): ToolSnapshot {
  const t = emptyRoot ? { ...tools[tool], installed: [] as string[] } : tools[tool];
  return {
    active: t.installed.includes(t.active) ? t.active : null,
    activeProblem: null,
    versions: t.installed.map((v) => ({
      name: t.folder(v),
      dir: `${root}\\bin\\${tool}\\${t.folder(v)}`,
      version: v,
      active: v === t.active,
      npm: tool === "node" ? (v.startsWith("16") ? "8.19.4" : "11.13.0") : null,
      globals: tool === "node" && v.startsWith("24") ? ["eas-cli", "neon"] : [],
      pip: tool === "python" ? "25.3" : null,
      build: tool === "java" ? `${v}+1-LTS` : null,
      problem: null,
    })),
    link: `${root}\\bin\\${tool}\\current`,
    dir: `${root}\\bin\\${tool}`,
  };
}

function toolCatalog(tool: Tool): ToolCatalogView {
  const t = tools[tool];
  const rows: ToolEntry[] = t.releases.map(({ v, d, lts, sec }) => {
    const base = {
      tool,
      version: v,
      name: t.folder(v),
      url: t.url(v),
      file: t.file(v),
      date: d,
      channel: lts && tool === "composer" ? ("lts" as const) : t.channel,
      lts,
      security: sec,
      npm: tool === "node" ? "11.13.0" : null,
      size: t.size,
      sha256: null,
      ...(tool === "composer" ? { minPhp: lts ? "5.3.2" : "7.2.5", until: lts ? "2026-12-31" : null } : {}),
    };
    return t.installed.includes(v)
      ? { ...base, state: "installed" as const, active: t.active === v }
      : { ...base, state: "available" as const };
  });
  const updates =
    tool === "git"
      ? [{ from: t.folder(t.installed[0]), to: t.folder(t.releases[0].v), version: t.releases[0].v }]
      : [];
  return { entries: rows, fetched_at: "2026-11-24T15:10:00", error: null, updates, packages: samplePackages(rows) };
}

// Services (phase 8).
export const svcState: Record<string, ServiceStatus["state"]> = {
  mysql: "running",
  postgresql: "running",
  mailpit: "stopped",
  nginx: "running",
  "php-8.4": "running",
  "php-8.5": "running",
};
const svcInfo: Record<string, { label: string; pid: number; ports: number[] }> = {
  mysql: { label: "MySQL 8.4.13.1", pid: 18_224, ports: [3306] },
  postgresql: { label: "PostgreSQL 18.7", pid: 19_010, ports: [5433] },
  mailpit: { label: "Mailpit 1.34.0", pid: 20_116, ports: [1025, 8025] },
  nginx: { label: "Nginx 1.30.8", pid: 21_400, ports: [80, 443] },
  "php-8.4": { label: "PHP 8.4.27 (sites)", pid: 21_388, ports: [9084] },
  "php-8.5": { label: "PHP 8.5.12 (sites)", pid: 21_392, ports: [9085] },
};
export function service(key: string): ServiceStatus {
  const running = svcState[key] === "running";
  const base = {
    key,
    label: svcInfo[key].label,
    pid: running ? svcInfo[key].pid : null,
    ports: svcInfo[key].ports,
    since: running ? "2026-11-24T09:12:40" : null,
    uptimeSecs: running ? 3_725 : null,
    restarts: 0,
    conflicts: [],
    log: `${root}\\data\\logs\\${key}.log`,
  };
  return { ...base, state: svcState[key] } as ServiceStatus;
}

export const services = () =>
  ["mysql", "postgresql", "mailpit", "nginx", "php-8.4", "php-8.5"]
    .filter((k) => !k.startsWith("php-") || svcState[k] !== "stopped")
    .map(service);

// Web (phase 9): Nginx, the sites and HTTPS.
type MockSite = { name: string; php: string; https: boolean; folder: string; composer: string | null; listen?: string };
export const laragonWww = "C:\\laragon\\www";
export const mockSites: MockSite[] = [
  { name: "acme-shop", php: "active", https: true, folder: `${laragonWww}\\acme-shop`, composer: "^8.3" },
  { name: "health-cms", php: "active", https: true, folder: `${laragonWww}\\health-cms`, composer: "^8.2" },
  { name: "clinic-reports-system", php: "8.5", https: true, folder: `${laragonWww}\\clinic-reports-system`, composer: "^8.5" },
  { name: "portfolio-website", php: "active", https: true, folder: `${laragonWww}\\portfolio-website`, composer: null },
  { name: "ledger", php: "active", https: true, folder: `${laragonWww}\\ledger`, composer: "^8.1" },
  { name: "store-api", php: "active", https: true, folder: `${laragonWww}\\store-api`, composer: "^8.3", listen: "127.0.0.1:8000" },
  { name: "store_exporter", php: "active", https: true, folder: `${laragonWww}\\store_exporter`, composer: "^7.4|^8.0" },
];
export const phpOf = (line: string) => {
  const v = line === "8.5" ? "8.5.12" : line === "8.3" ? "8.3.36" : "8.4.27";
  return { line, major: 8, minor: Number(line.split(".")[1]), version: v, name: `php-${v}-nts`, dir: `${root}\\bin\\php\\php-${v}-nts` };
};
export function sitesView(): Site[] {
  return (emptyRoot ? [] : mockSites).map((s) => ({
    name: s.name,
    kind: "auto",
    folder: s.folder,
    root: s.name.startsWith("portfolio") ? s.folder : `${s.folder}\\public`,
    domains: [`${s.name}.test`, `${s.name}.localhost`],
    phpChoice: s.php,
    php: phpOf(s.php === "active" ? "8.4" : s.php),
    https: s.https,
    clientMaxBodySize: null,
    listen: s.listen ? [{ address: s.listen, https: false, default: true }] : [],
    composerPhp: s.composer,
    problems: [],
  }));
}

export const postgres: ExternalService[] = [
  {
    name: "postgresql-x64-17",
    display: "postgresql-x64-17 - PostgreSQL Server 17",
    running: true,
    automatic: true,
    pid: 6_260,
    listens: ["0.0.0.0:5432", "[::]:5432"],
  },
];

function toolUpdatePlan(tool: Tool, name: string): ToolUpdatePlan {
  const e = toolCatalog(tool).entries[0];
  return {
    tool,
    from: name,
    fromVersion: "24.16.0",
    active: true,
    install: { release: e, dest: `${root}\\bin\\${tool}\\${e.name}`, zip: e.file, zipReady: false, carryFrom: name },
    globals: ["eas-cli", "neon"],
  };
}

export function project(): ProjectView {
  return {
    dir: `${root}\\apps\\site`,
    resolution: {
      spec: { file: `${root}\\apps\\site\\.nvmrc`, source: "nvmrc", raw: "lts/krypton" },
      understood: true,
      installed: { name: "node-v24.22.3-win-x64", version: "24.22.3", dir: `${root}\\bin\\node\\node-v24.22.3-win-x64` },
      suggestion: null,
    },
  };
}

export function snapshot(): Snapshot {
  return {
    active: names.find((n) => n[0] === active)?.[1] ?? null,
    active_problem: null,
    builds: names.map(([name, version, compiler]) => ({
      name,
      dir: `${root}\\bin\\php\\${name}`,
      version,
      compiler,
      active: name === active,
    })),
    integration: {
      items: [
        { name: `${root}\\bin\\php\\current`, present: userPathOk },
        { name: `${root}\\bin\\composer`, present: true },
        { name: `${root}\\data\\composer\\vendor\\bin`, present: true },
        { name: `${root}\\bin\\wb`, present: true },
        { name: `${root}\\bin\\git\\current\\cmd`, present: true },
        { name: "COMPOSER_HOME", present: true },
        { name: `${root}\\bin\\pnpm\\current`, present: true },
        { name: `${root}\\bin\\node\\current`, present: true },
        { name: `${root}\\data\\pnpm\\bin`, present: true },
        { name: `${root}\\bin\\yarn`, present: true },
        { name: `${root}\\data\\yarn\\bin`, present: true },
        { name: `${root}\\bin\\bun\\current`, present: true },
        { name: `${root}\\data\\bun\\bin`, present: true },
        { name: `${root}\\bin\\deno\\current`, present: true },
        { name: `${root}\\data\\deno\\bin`, present: true },
        { name: `${root}\\bin\\python\\current`, present: true },
        { name: `${root}\\bin\\python\\current\\Scripts`, present: true },
        { name: `${root}\\bin\\uv\\current`, present: true },
        { name: `${root}\\data\\uv\\bin`, present: true },
        { name: "PIP_CACHE_DIR", present: true },
        { name: "PYTHONUSERBASE", present: true },
        { name: "UV_CACHE_DIR", present: true },
        { name: "UV_PYTHON_DOWNLOADS", present: true },
        { name: "PNPM_HOME", present: true },
        { name: "BUN_INSTALL", present: true },
        { name: "DENO_DIR", present: true },
        { name: `${root}\\bin\\node\\current (junction)`, present: true },
      ],
      can_integrate: !userPathOk,
      can_disconnect: true,
    },
    node: toolSnap("node"),
    pnpm: toolSnap("pnpm"),
    yarn: toolSnap("yarn"),
    bun: toolSnap("bun"),
    deno: toolSnap("deno"),
    python: toolSnap("python"),
    java: toolSnap("java"),
    uv: toolSnap("uv"),
    mysql: toolSnap("mysql"),
    mailpit: toolSnap("mailpit"),
    nginx: toolSnap("nginx"),
    postgresql: toolSnap("postgresql"),
    cloudflared: toolSnap("cloudflared"),
    composer: toolSnap("composer"),
    sqlite: toolSnap("sqlite"),
    git: toolSnap("git"),
    sites: sitesView().map((s) => [s.name, `https://${s.domains[0]}/`]),
    services: services(),
    windows: postgres,
    features: Object.fromEntries(FEATURES.map((f) => [f, !featuresOff.has(f)])),
  };
}

// --------------------------------------------------------- phase 5 samples

export const win = (...parts: string[]) => parts.join("\\");
const archived = [
  ["php-8.3.35-nts-Win32-vs16-x64", "8.3.35", "vs16", "spdx"],
  ["php-8.3.33-nts-Win32-vs16-x64", "8.3.33", "vs16", "spdx"],
  ["php-8.3.32-nts-Win32-vs16-x64", "8.3.32", "vs16", "none"],
  ["php-8.1.33-nts-Win32-vs16-x64", "8.1.33", "vs16", "none"],
] as const;
let removed: string[] = [];
/** Downloaded packages the page deleted. */
let deletedPackages: string[] = [];

/** One installed and one available version still have their package. */
function samplePackages(entries: { name: string; state: string }[]) {
  const names = ["installed", "available"].flatMap((state) => entries.find((e) => e.state === state)?.name ?? []);
  return names
    .filter((n) => !deletedPackages.includes(n))
    .map((name) => ({ name, path: win(root, "data", "downloads", name), bytes: 31_000_000 }));
}
export let jobs: Job[] = [];
export function setJobs(next: Job[]) {
  jobs = next;
}

function catalog(): CatalogView {
  const installed = (n: string) => names.some((x) => x[0] === n) && !removed.includes(n);
  const entry = (
    name: string,
    version: string,
    compiler: string,
    latest: boolean,
    checksum: "published" | "spdx" | "none",
  ): CatalogEntry | null => {
    const base = {
      name,
      zip: `${name}.zip`,
      url: `https://downloads.php.net/~windows/releases/${latest ? "" : "archives/"}${name}.zip`,
      version,
      compiler,
      size: 33 * 1024 * 1024,
      date: latest ? "2026-10-26" : "2026-09-22",
      latest,
      checksum:
        checksum === "published"
          ? { kind: "published" as const, sha256: "0".repeat(64) }
          : checksum === "spdx"
            ? { kind: "spdx" as const, url: "https://downloads.php.net/x.spdx.json" }
            : { kind: "none" as const },
    };
    if (installed(name)) return { ...base, state: "installed", active: name === active };
    if (checksum === "none") return null;
    if (name.includes("8.3.33")) return { ...base, state: "downloaded" };
    return { ...base, state: "available" };
  };
  const latest = [
    ...names.map(([n, v, c]) => [n, v, c] as const),
    ["php-8.1.34-nts-Win32-vs16-x64", "8.1.34", "vs16"] as const,
  ];
  const entries = [
    ...latest.map(([n, v, c]) => entry(n, v, c, true, "published")),
    ...archived.map(([n, v, c, k]) => entry(n, v, c, false, k)),
  ]
    .filter((e): e is CatalogEntry => e !== null)
    .sort((a, b) => b.version.localeCompare(a.version, "en", { numeric: true }));
  return {
    entries,
    fetched_at: "2026-11-17T19:37:38",
    error: null,
    packages: samplePackages(entries),
    updates: removed.includes(names[2][0]) ? [] : [{ from: names[2][0], to: "php-8.3.37-nts-Win32-vs16-x64", version: "8.3.37" }],
  };
}

function pushJob(name: string, version: string, from: string | null, tool: Job["tool"] = "php"): Job {
  const job: Job = {
    id: jobs.length + 1,
    kind: from ? "update" : "install",
    tool,
    name,
    version,
    from,
    status: "running",
    stage: { stage: "downloading", file: `${name}.zip`, done: 14 * 1024 * 1024, total: 33 * 1024 * 1024 },
    outcome: null,
  };
  jobs = [...jobs, job];
  return job;
}

function sampleJobs(): Job[] {
  if (jobs.length > 0) return jobs;
  // `?page=setup-progress`: a setup in the middle of a download.
  const page =
    new URLSearchParams(location.search).get("page") ??
    (window as unknown as { __WB_START_PAGE?: string }).__WB_START_PAGE;
  if (page === "setup-progress")
    return [
      {
        id: 101,
        kind: "setup",
        tool: "project",
        name: "setup",
        version: "",
        from: null,
        status: "running",
        stage: { stage: "downloading", file: "node-v22.12.0-win-x64.zip", done: 18_400_000, total: 32_100_000 },
        step: {
          stage: "step",
          what: "setup-install",
          key: "setup-install" as never,
          done: 3,
          total: 11,
          line: "node",
          from: 27,
          to: 36,
          lines: 0,
        },
        outcome: null,
      },
    ];
  return [
    {
      id: 100,
      kind: "install",
      tool: "php",
      name: "php-8.1.34-nts-Win32-vs16-x64",
      version: "8.1.34",
      from: null,
      status: "failed",
      message:
        "https://downloads.php.net/...: connection reset. O download parcial ficou guardado: \"Tentar de novo\" continua de onde parou.",
      stage: null,
      outcome: null,
    },
  ];
}

function updatePlan(name: string): UpdatePlan {
  return {
    from: name,
    from_version: names.find((n) => n[0] === name)?.[1] ?? "?",
    active: name === active,
    install: {
      release: catalog().entries.find((e) => e.name === names[2][0])!,
      dest: win(root, "bin", "php", names[2][0]),
      zip: win(root, "data", "downloads", "php", `${names[2][0]}.zip`),
      zip_ready: false,
      pecl: [],
    },
    not_carried: [{ kind: "value-differs", key: "memory_limit", expected: "2048M", found: "512M" }],
    extra_extensions: ["sockets"],
    report_error: null,
  };
}

export const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
let appSettings: AppSettings = { schemaVersion: 1, accent: "brand" };

/** What a feature's mock returns for a command that is not its own. */
export const UNHANDLED = Symbol("unhandled");

export async function mockInvoke(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  await wait(cmd === "doctor" ? 400 : cmd === "get_build_details" ? 150 : 20);
  switch (cmd) {
    case "get_state":
      return snapshot();
    case "use_version":
      active = String(args?.name);
      return snapshot();
    case "get_accent":
      return {
        accent: "#0078d4",
        dark1: "#005fb8",
        dark2: "#004c87",
        dark3: "#003d6b",
        light1: "#4cc2ff",
        light2: "#60cdff",
        light3: "#99ebff",
      };
    case "window_ready":
      return 312;
    case "show_window":
      return null;
    case "get_catalog":
      await wait(args?.refresh ? 600 : 100);
      return catalog();
    case "get_jobs":
      return sampleJobs();
    case "install_version": {
      const e = catalog().entries.find((x) => x.name === args?.name)!;
      return pushJob(e.name, e.version, null);
    }
    case "plan_update":
      return updatePlan(String(args?.name));
    case "apply_update":
      return pushJob(names[2][0], names[2][1], String(args?.name));
    case "cancel_job":
    case "dismiss_job":
      jobs = jobs.filter((j) => j.id !== args?.id);
      return null;
    case "retry_job":
      return null;
    case "plan_remove":
      if (args?.name === active) throw new Error("é a versão ativa");
      return {
        name: args?.name,
        dir: win(root, "bin", "php", String(args?.name)),
        version: names.find((n) => n[0] === args?.name)?.[1] ?? "?",
        bytes: 92_000_000,
        files: 84,
        only_build: false,
        needed_by_composer: false,
        package_bytes: 31_000_000,
      };
    case "delete_package":
      deletedPackages = [...deletedPackages, String(args?.name)];
      return null;
    case "apply_remove":
      await wait(500);
      removed = [...removed, String(args?.name)];
      return null;
    case "get_tool_catalog":
      await wait(args?.refresh ? 600 : 100);
      return toolCatalog(args?.tool as Tool);
    case "use_tool_version":
      tools[args?.tool as Tool].active = versionOf(args?.tool as Tool, String(args?.name));
      return snapshot();
    case "install_tool_version": {
      const e = toolCatalog(args?.tool as Tool).entries.find((x) => x.name === args?.name)!;
      return pushJob(e.name, e.version, null, args?.tool as Tool);
    }
    case "plan_tool_update":
      return toolUpdatePlan(args?.tool as Tool, String(args?.name));
    case "apply_tool_update":
      return pushJob("node-v24.22.3-win-x64", "24.22.3", String(args?.name), args?.tool as Tool);
    case "plan_tool_remove":
      return {
        name: args?.name,
        dir: win(root, "bin", String(args?.tool), String(args?.name)),
        version: versionOf(args?.tool as Tool, String(args?.name)),
        bytes: 98_000_000,
        files: 2_310,
        only_build: tools[args?.tool as Tool].installed.length === 1,
        needed_by_composer: false,
        package_bytes: 31_000_000,
        leftovers: {
          launchers: [],
          vars: [],
          defaultManager: false,
          lineLinks: [],
          neededBy: [],
        },
      };
    case "apply_tool_remove": {
      await wait(400);
      const t = tools[args?.tool as Tool];
      const v = versionOf(args?.tool as Tool, String(args?.name));
      t.installed = t.installed.filter((x) => x !== v);
      return null;
    }
    case "get_composer_info":
      return {
        standing: { state: "managed" },
        launchers: "ours",
        home: win(root, "data", "composer"),
        cacheDir: win(root, "data", "composer", "cache"),
        cacheBytes: 412_000_000,
        globals: [
          { name: "laravel/installer", constraint: "^5.20" },
          { name: "nesbot/carbon", constraint: "*" },
        ],
        bins: ["laravel", "carbon"],
        auth: [
          { kind: "github-oauth", host: "github.com" },
          { kind: "http-basic", host: "repo.packagist.example" },
        ],
        authFile: true,
      };
    case "get_tool_paths":
      return {
        npmCache: win(root, "data", "npm-cache"),
        pnpmHome: win(root, "data", "pnpm"),
        pnpmStore: win(root, "data", "pnpm", "store"),
        pnpmCache: win(root, "data", "pnpm-cache"),
        pnpmState: win(root, "data", "pnpm-state"),
        pipCache: win(root, "data", "pip-cache"),
        pythonUserBase: win(root, "data", "python-user"),
        uvCache: win(root, "data", "uv-cache"),
        uvPython: win(root, "data", "uv", "python"),
        uvTools: win(root, "data", "uv", "tools"),
        uvToolBin: win(root, "data", "uv", "bin"),
        yarnCache: win(root, "data", "yarn", "cache"),
        yarnGlobal: win(root, "data", "yarn", "global"),
        yarnBerry: win(root, "data", "yarn", "berry"),
        yarnGlobalBin: win(root, "data", "yarn", "bin"),
        bunHome: win(root, "data", "bun"),
        bunCache: win(root, "data", "bun", "install", "cache"),
        bunGlobalBin: win(root, "data", "bun", "bin"),
        denoHome: win(root, "data", "deno"),
        denoCache: win(root, "data", "deno", "cache"),
        denoGlobalBin: win(root, "data", "deno", "bin"),
      };
    case "python_venvs_using":
      return [];
    case "open_tool_folder":
    case "open_tool_terminal":
      return null;
    case "get_app_settings":
      return appSettings;
    case "set_app_settings":
      appSettings = { ...appSettings, accent: args?.accent as AppSettings["accent"] };
      return appSettings;
    case "set_language":
      appSettings = { ...appSettings, language: args?.language as string };
      return appSettings;
    case "set_theme":
      appSettings = { ...appSettings, theme: args?.theme as AppSettings["theme"] };
      return appSettings;
    case "set_package_manager": {
      const m = args?.manager as PackageManagerId | null;
      appSettings = { ...appSettings, node: m ? { packageManager: m } : undefined };
      return appSettings;
    }
    case "yarn_which": {
      const dir = String(args?.dir);
      const bin = (v: string) => win(root, "bin", "yarn", `yarn-${v}`);
      if (/pnpm/i.test(dir))
        return { folder: dir, refusal: { kind: "other-manager", manager: "pnpm" }, message: "This project uses pnpm (packageManager in package.json), not Yarn." };
      if (/missing/i.test(dir))
        return { folder: dir, refusal: { kind: "not-installed", requested: "2.4.3" }, message: "This project asks for Yarn 2.4.3, which is not installed: wb yarn install 2.4.3 --apply" };
      if (/path/i.test(dir))
        return { folder: dir, choice: { kind: "yarn-path", rc: `${dir}\\.yarnrc.yml`, script: `${dir}\\.yarn\\releases\\yarn-3.8.7.cjs` } };
      if (/y4|berry|-pm/i.test(dir))
        return { folder: dir, choice: { kind: "pinned", package: `${dir}\\package.json`, requested: "4.19.0", version: "4.19.0", dir: bin("4.19.0") } };
      return { folder: dir, choice: { kind: "active", version: "1.22.22", dir: bin("1.22.22") } };
    }
    case "set_dashboard": {
      const order = args?.order as string[];
      const hidden = args?.hidden as string[];
      appSettings = { ...appSettings, dashboard: order.length || hidden.length ? { order, hidden } : undefined };
      return appSettings;
    }
    case "copy_text":
      return null;
  }
  const handlers = await Promise.all([
    import("../features/cleanup/mock").then((m) => m.cleanupMock),
    import("../features/clis/mock").then((m) => m.clisMock),
    import("../features/dashboard/mock").then((m) => m.dashboardMock),
    import("../features/databases/mock").then((m) => m.databasesMock),
    import("../features/doctor/mock").then((m) => m.doctorMock),
    import("../features/git/mock").then((m) => m.gitMock),
    import("../features/java/mock").then((m) => m.javaMock),
    import("../features/mail/mock").then((m) => m.mailMock),
    import("../features/node/mock").then((m) => m.nodeMock),
    import("../features/php/mock").then((m) => m.phpMock),
    import("../features/projects/mock").then((m) => m.projectsMock),
    import("../features/selfupdate/mock").then((m) => m.selfUpdateMock),
    import("../features/settings/mock").then((m) => m.settingsMock),
    import("../features/setup/mock").then((m) => m.setupMock),
    import("../features/transfer/mock").then((m) => m.transferMock),
    import("../features/web/mock").then((m) => m.webMock),
  ]);
  for (const handle of handlers) {
    const r = await handle(cmd, args);
    if (r !== UNHANDLED) return r;
  }
  return null;
}
