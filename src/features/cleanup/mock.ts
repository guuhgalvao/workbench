// Sample data for `npm run dev`: the Limpeza screen and the Espaço card (phase
// 11). Loaded by lib/mock.ts, only in a plain browser.
import { root, UNHANDLED } from "../../lib/mock";
import type { CleanItem, CleanupView } from "./api";

// ----------------------------------------------------------------- cleanup

const MB = 1024 * 1024;
function cleanItem(
  category: CleanItem["category"],
  kind: string,
  label: string,
  bytes: number,
  freeable: number,
  extra: Partial<CleanItem> = {},
): CleanItem {
  const path = extra.project ? `${extra.project}\\${label}` : `${root}\\${label}`;
  return {
    id: `${category}:${kind}:${path}`.toLowerCase(),
    category,
    kind,
    label,
    path,
    target: { kind: "whole" },
    removal: { how: "permanent" },
    size: { bytes, files: Math.round(bytes / 20000), freeable, links: 0, errors: 0, newest: 0 },
    marked: true,
    ...extra,
  };
}
const proj = (name: string, apps = true) => `${root}\\${apps ? "apps" : "www"}\\${name}`;
let cleanupView: CleanupView = {
  scan: {
    when: "2026-11-28T14:02:10",
    at: 0,
    tookMs: 11800,
    root,
    freeBytes: 107 * 1024 * MB,
    projects: [
      { path: proj("mobile-app"), name: "mobile-app", site: false, git: true, managers: ["yarn"], idleDays: 19 },
      { path: proj("shop-web"), name: "shop-web", site: false, git: true, managers: ["pnpm"], idleDays: 3 },
      { path: proj("landing"), name: "landing", site: false, git: true, managers: ["pnpm"], idleDays: 32 },
      { path: proj("shop-api", false), name: "shop-api", site: true, git: true, managers: ["npm", "composer"], idleDays: 2 },
      { path: proj("blog-cms", false), name: "blog-cms", site: true, git: true, managers: ["composer"], idleDays: 41 },
      { path: proj("sketch"), name: "sketch", site: false, git: false, managers: ["npm"], idleDays: 80 },
    ],
    items: [
      cleanItem("build", "build-output", "android\\app\\build", 4289 * MB, 4283 * MB, { project: proj("mobile-app") }),
      cleanItem("build", "build-output", "android\\app\\.cxx", 787 * MB, 786 * MB, { project: proj("mobile-app") }),
      cleanItem("build", "build-output", ".next", 1442 * MB, 1442 * MB, { project: proj("shop-web") }),
      cleanItem("build", "build-output", ".next", 111 * MB, 111 * MB, { project: proj("landing") }),
      cleanItem("deps", "node-modules", "node_modules", 887 * MB, 57 * MB, { project: proj("shop-web"), reinstall: "pnpm install" }),
      cleanItem("deps", "node-modules", "node_modules", 846 * MB, 3 * MB, {
        project: proj("landing"),
        reinstall: "pnpm install",
        blocked: { code: "in-use", detail: "node.exe (pid 4120)" },
      }),
      cleanItem("deps", "vendor", "vendor", 196 * MB, 196 * MB, { project: proj("shop-api", false), reinstall: "composer install" }),
      cleanItem("deps", "vendor", "vendor", 153 * MB, 153 * MB, { project: proj("blog-cms", false), reinstall: "composer install" }),
      cleanItem("deps", "node-modules", "node_modules", 12 * MB, 12 * MB, {
        project: proj("sketch"),
        reinstall: "npm install",
        marked: false,
        note: { code: "no-lockfile" },
      }),
      cleanItem("laravel", "laravel-views", "storage\\framework\\views", 2 * MB, 2 * MB, { project: proj("shop-api", false) }),
      cleanItem("laravel", "laravel-logs", "storage\\logs", 3 * MB, 3 * MB, {
        project: proj("blog-cms", false),
        removal: { how: "trash" },
        marked: false,
      }),
      cleanItem("npm", "npm-cache", "data\\npm-cache", 421 * MB, 410 * MB, {
        removal: { how: "command", program: "node.exe", args: ["cache", "clean", "--force"], env: [] },
      }),
      cleanItem("pnpm", "pnpm-store", "data\\pnpm\\store", 2758 * MB, 206 * MB, {
        removal: { how: "command", program: "pnpm.exe", args: ["store", "prune"], env: [] },
      }),
      cleanItem("pnpm", "pnpm-cache", "data\\pnpm-cache", 744 * MB, 651 * MB),
      cleanItem("yarn", "yarn-cache", "data\\yarn\\cache", 311 * MB, 311 * MB),
      cleanItem("bun", "bun-cache", "data\\bun\\install\\cache", 92 * MB, 92 * MB),
      cleanItem("composer", "composer-cache", "data\\composer\\cache", 181 * MB, 181 * MB, {
        removal: { how: "command", program: "php.exe", args: ["clear-cache"], env: [] },
      }),
      cleanItem("downloads", "downloads-old", "data\\downloads (downloads-old)", 133 * MB, 133 * MB, {
        target: { kind: "entries", paths: ["a", "b", "c", "d"] },
      }),
      cleanItem("downloads", "downloads-installed", "data\\downloads (downloads-installed)", 600 * MB, 600 * MB, {
        note: { code: "installed" },
        target: { kind: "entries", paths: ["a", "b"] },
      }),
      cleanItem("downloads", "downloads-reused", "data\\downloads (downloads-reused)", 120 * MB, 120 * MB, {
        marked: false,
        note: { code: "reused" },
        target: { kind: "entries", paths: ["a"] },
      }),
      cleanItem("webview", "webview-cache", "data\\webview2", 10 * MB, 10 * MB, { blocked: { code: "window-open" } }),
      cleanItem("temp", "tmp-files", "tmp (tmp-files)", 0.3 * MB, 0.3 * MB, { target: { kind: "entries", paths: ["a", "b"] } }),
      cleanItem("logs", "php-error-log", "tmp\\php_errors.log", 0.25 * MB, 0.25 * MB, { removal: { how: "trash" }, marked: false }),
      cleanItem("backups", "backups", "data\\backup", 2 * MB, 2 * MB, {
        removal: { how: "trash" },
        target: { kind: "entries", paths: Array.from({ length: 31 }, (_, i) => String(i)) },
      }),
      cleanItem("versions", "php-version", "php-7.4.33-nts-Win32-vc15-x64", 67 * MB, 67 * MB, {
        removal: { how: "suggestion" },
        marked: false,
        version: "php-7.4.33-nts-Win32-vc15-x64",
      }),
      cleanItem("versions", "node-version", "node-v16.20.2-win-x64", 71 * MB, 71 * MB, {
        removal: { how: "suggestion" },
        marked: false,
        version: "node-v16.20.2-win-x64",
        note: { code: "wanted-by", detail: "legacy-app" },
      }),
      cleanItem("leftovers", "ssl-site", "etc\\ssl\\sites\\old-site.*", 0.01 * MB, 0.01 * MB, {
        removal: { how: "trash" },
        marked: false,
      }),
    ],
    archive: [
      { name: "laragon", path: `${root}\\_archive\\laragon`, bytes: 2305 * MB },
      { name: "workbench-exe-phase10", path: `${root}\\_archive\\workbench-exe-phase10`, bytes: 20 * MB },
    ],
    cancelled: false,
  },
  report: {
    when: "2026-11-28T14:05:00",
    estimated: 1900 * MB,
    freeBefore: 100 * 1024 * MB,
    freeAfter: 101.8 * 1024 * MB,
    cancelled: false,
    results: [
      {
        id: "x",
        category: "deps",
        kind: "node-modules",
        label: "node_modules",
        path: `${proj("shop-web")}\\node_modules`,
        project: proj("shop-web"),
        outcome: "kept",
        reason: "in use by another process (sharing violation)",
        estimated: 57 * MB,
        reinstall: "pnpm install",
      },
      {
        id: "y",
        category: "deps",
        kind: "vendor",
        label: "vendor",
        path: `${proj("blog-cms", false)}\\vendor`,
        project: proj("blog-cms", false),
        outcome: "removed",
        estimated: 153 * MB,
        reinstall: "composer install",
      },
    ],
  },
  settings: { roots: [], idleDays: 30, backupDays: 30, reminderGb: 5 },
  webviewOnClose: false,
};

export async function cleanupMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_cleanup":
      return cleanupView;
    case "start_clean_scan":
    case "apply_clean":
    case "open_cleanup_folder":
      return null;
    case "set_cleanup_settings":
      cleanupView = { ...cleanupView, settings: args?.settings as CleanupView["settings"] };
      return null;
    default:
      return UNHANDLED;
  }
}
