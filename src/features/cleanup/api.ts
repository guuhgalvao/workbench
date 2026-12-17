// Limpeza (phase 11): the scan, the items and the run.
import { call, on } from "../../lib/api";

/** `cleanup::Category`. */
export type CleanCategory =
  | "deps"
  | "build"
  | "laravel"
  | "npm"
  | "pnpm"
  | "yarn"
  | "bun"
  | "deno"
  | "composer"
  | "python"
  | "downloads"
  | "webview"
  | "temp"
  | "logs"
  | "backups"
  | "versions"
  | "leftovers";

export type CleanNote = { code: string; detail?: string };
export type CleanSize = {
  bytes: number;
  files: number;
  /** What the removal frees (hard links to the pnpm store do not count). */
  freeable: number;
  links: number;
  errors: number;
  newest: number;
};

/** `cleanup::Item`. */
export type CleanItem = {
  id: string;
  category: CleanCategory;
  kind: string;
  label: string;
  path: string;
  project?: string;
  target: { kind: "whole" } | { kind: "entries"; paths: string[] };
  removal:
    | { how: "permanent" }
    | { how: "trash" }
    | { how: "command"; program: string; args: string[]; env: [string, string][] }
    | { how: "suggestion" };
  size: CleanSize;
  reinstall?: string;
  marked: boolean;
  note?: CleanNote;
  blocked?: CleanNote;
  version?: string;
};

export type CleanProject = {
  path: string;
  name: string;
  site: boolean;
  git: boolean;
  managers: string[];
  newest?: number;
  idleDays?: number;
};

export type CleanScan = {
  when: string;
  at: number;
  tookMs: number;
  root: string;
  freeBytes: number;
  items: CleanItem[];
  projects: CleanProject[];
  archive: { name: string; path: string; bytes: number }[];
  cancelled: boolean;
};

export type CleanResult = {
  id: string;
  category: CleanCategory;
  kind: string;
  label: string;
  path: string;
  project?: string;
  outcome: "removed" | "partial" | "kept";
  reason?: string;
  estimated: number;
  measured?: number;
  reinstall?: string;
};

export type CleanReport = {
  when: string;
  results: CleanResult[];
  estimated: number;
  freeBefore: number;
  freeAfter: number;
  cancelled: boolean;
};

export type CleanupSettings = {
  roots: string[];
  exclude?: string[];
  idleDays: number;
  backupDays: number;
  reminderGb: number;
};

export type CleanupView = {
  scan: CleanScan | null;
  report: CleanReport | null;
  settings: CleanupSettings;
  webviewOnClose: boolean;
};

export const getCleanup = () => call<CleanupView>("get_cleanup");
export const startCleanScan = () => call<void>("start_clean_scan");
export const applyClean = (ids: string[], webviewOnClose: boolean) =>
  call<void>("apply_clean", { ids, webviewOnClose });
export const setCleanupSettings = (settings: CleanupSettings) =>
  call<void>("set_cleanup_settings", { settings });
export const openCleanupFolder = (path: string) => call<void>("open_cleanup_folder", { path });
/** An analysis or a cleaning ended, or the settings changed. */
export const onCleanupChanged = (cb: () => void) => on<null>("cleanup-changed", () => cb());
