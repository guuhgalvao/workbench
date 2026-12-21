// The bridge to the app: call and on, the state, the queue of downloads, the
// versions of every tool, the app settings and the events every screen uses.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { ExternalService, ServiceStatus } from "../features/dashboard/api";
import type { Deviation } from "../features/doctor/api";
import type { DeleteStep, NewStep } from "../features/projects/api";
import type { Feature } from "./features";

/** A PHP build in bin\php (mirrors `Build` in src-tauri/src/state.rs). */
export type Build = {
  name: string;
  dir: string;
  version: string;
  compiler: string;
  active: boolean;
};

export type IntegrationItem = { name: string; present: boolean };

export type IntegrationStatus = {
  items: IntegrationItem[];
  can_integrate: boolean;
  can_disconnect: boolean;
};

/** What the tray menu shows (mirrors `Snapshot` in src-tauri/src/state.rs). */
export type Snapshot = {
  active: string | null;
  active_problem: string | null;
  builds: Build[];
  integration: IntegrationStatus;
  node: ToolSnapshot;
  pnpm: ToolSnapshot;
  /** Phase 19: Yarn, Bun and Deno. */
  yarn: ToolSnapshot;
  bun: ToolSnapshot;
  deno: ToolSnapshot;
  /** Phase 14: Python and uv. */
  python: ToolSnapshot;
  uv: ToolSnapshot;
  /** Phase 20: the JDKs. */
  java: ToolSnapshot;
  /** Phase 21: the `sqlite3` of the projects. */
  sqlite: ToolSnapshot;
  /** Phase 8. */
  mysql: ToolSnapshot;
  mailpit: ToolSnapshot;
  /** Phase 9: Nginx and the sites (name, address) of the tray. */
  nginx: ToolSnapshot;
  /** Phase 12: the PostgreSQL of Workbench. */
  postgresql: ToolSnapshot;
  /** Phase 13: the client of the Quick Tunnel ("Compartilhar"). */
  cloudflared: ToolSnapshot;
  /** Phase 18: the Composer versions. */
  composer: ToolSnapshot;
  /** Phase 18: the Git of Workbench (one version only). */
  git: ToolSnapshot;
  sites: [string, string][];
  services: ServiceStatus[];
  windows: ExternalService[];
  /** Phase 25: the areas in use, on or off. */
  features?: Partial<Record<Feature, boolean>>;
};

/** Node, pnpm (phase 7), MySQL and Mailpit (phase 8), Nginx (phase 9),
 * PostgreSQL (phase 12), cloudflared (phase 13), Python and uv (phase 14),
 * Composer and Git (phase 18), Yarn, Bun and Deno (phase 19), the JDK
 * (phase 20), SQLite (phase 21). */
export type Tool =
  | "node"
  | "pnpm"
  | "mysql"
  | "mailpit"
  | "nginx"
  | "postgresql"
  | "cloudflared"
  | "composer"
  | "git"
  | "python"
  | "uv"
  | "yarn"
  | "bun"
  | "deno"
  | "java"
  | "sqlite";

/** An installed Node or pnpm version (mirrors `ToolVersion` in state.rs). */
export type ToolVersion = {
  name: string;
  dir: string;
  version: string;
  active: boolean;
  npm: string | null;
  globals: string[];
  /** Python: the pip of the version. */
  pip: string | null;
  /** Java: the build of its `release` file. */
  build: string | null;
  problem: string | null;
};

export type ToolSnapshot = {
  active: string | null;
  activeProblem: string | null;
  versions: ToolVersion[];
  link: string;
  dir: string;
};

export type Accent = {
  accent: string;
  dark1: string;
  dark2: string;
  dark3: string;
  light1: string;
  light2: string;
  light3: string;
};

// ------------------------------------------------- version management (phase 5)

export type Checksum =
  | { kind: "published"; sha256: string }
  | { kind: "spdx"; url: string }
  | { kind: "none" };

/** `catalog::Release` + `catalog::EntryState` (flattened). */
export type CatalogEntry = {
  name: string;
  zip: string;
  url: string;
  version: string;
  compiler: string;
  size: number | null;
  date: string | null;
  latest: boolean;
  checksum: Checksum;
} & (
  | { state: "installed"; active: boolean }
  | { state: "downloaded" }
  | { state: "available" }
);

export type UpdateHint = { from: string; to: string; version: string };

export type CatalogView = {
  entries: CatalogEntry[];
  fetched_at: string | null;
  error: string | null;
  updates: UpdateHint[];
  packages: DownloadedPackage[];
};

/** `download::Stage`. */
export type Stage =
  | { stage: "resolving" }
  | { stage: "downloading"; file: string; done: number; total: number | null }
  | { stage: "verifying"; file: string }
  | { stage: "extracting"; done: number; total: number }
  | { stage: "checking" }
  | { stage: "configuring" }
  | { stage: "validating" }
  | { stage: "moving" }
  | { stage: "scanning"; what: string; done: number; total: number }
  | { stage: "cleaning"; what: string; done: number; total: number }
  | { stage: "transferring"; what: string; done: number; total: number | null }
  | {
      stage: "step";
      what: string;
      key: NewStep | DeleteStep;
      done: number;
      total: number;
      line: string | null;
      /** The band of the step in the whole job, in percent. */
      from: number;
      to: number;
      /** Lines its command wrote so far. */
      lines: number;
    }
  | { stage: "done" };

/** `inigen::NotApplied`. */
export type NotApplied = { item: string } & (
  | { reason: "dll-missing"; dll: string }
  | { reason: "pecl-unavailable"; url: string }
  | { reason: "pecl-failed"; message: string }
  | { reason: "template-missing"; path: string }
  | { reason: "cacert-missing"; path: string }
);

export type JobOutcome = {
  downloaded: boolean;
  not_applied: NotApplied[];
  final_problem: string | null;
  switched: boolean;
  missing_dlls: string[];
  old_removed: boolean;
  remove_problem: string | null;
  version_output: string | null;
  npm: string | null;
  clean_items?: number | null;
  clean_estimated?: number | null;
  clean_removed?: number | null;
  clean_kept?: number | null;
  clean_freed?: number | null;
  db_bytes?: number | null;
  db_file?: string | null;
  db_messages?: string[];
  /** New project (phase 13). */
  new_url?: string | null;
  new_folder?: string | null;
  new_check?: string | null;
};

/** `jobs::Job`. */
/** The id of a managed CLI (phase 25), from its manifest in the core. */
export type CliId = string & { readonly cli?: true };

export type Job = {
  id: number;
  kind:
    | "install"
    | "update"
    | "clean-scan"
    | "clean-run"
    | "db-import"
    | "db-export"
    | "db-backup"
    | "db-drop"
    | "db-empty"
    | "new-project"
    | "project-delete"
    | "setup"
    | "import";
  /** Or the id of a managed CLI (phase 25: `gh`, `kubectl`). */
  tool: "php" | Tool | "cleanup" | "project" | CliId;
  name: string;
  version: string;
  from: string | null;
  stage: Stage | null;
  /** The last step of a job made of steps (the setup, an import). */
  step?: Stage | null;
  outcome: JobOutcome | null;
} & (
  | { status: "queued" }
  | { status: "running" }
  | { status: "done" }
  | { status: "failed"; message: string }
  | { status: "cancelled" }
);

export type PeclItem = {
  name: string;
  version: string;
  url: string | null;
  zip: string;
  ready: boolean;
};

export type InstallPlan = {
  release: Omit<CatalogEntry, "state">;
  dest: string;
  zip: string;
  zip_ready: boolean;
  pecl: PeclItem[];
};

export type UpdatePlan = {
  from: string;
  from_version: string;
  active: boolean;
  install: InstallPlan;
  not_carried: Deviation[];
  extra_extensions: string[];
  report_error: string | null;
};

export type RemovePlan = {
  name: string;
  dir: string;
  version: string;
  bytes: number;
  files: number;
  only_build: boolean;
  /** The last PHP, with a Composer installed. */
  needed_by_composer: boolean;
  /** The downloaded package of the version, in `data\downloads` (0: none). */
  package_bytes: number;
};

/** A downloaded package still in `data\downloads` (`tools::packages`). */
export type DownloadedPackage = {
  /** The version folder it installs. */
  name: string;
  path: string;
  bytes: number;
};

/** A tool's removal plan, with what goes along (`integration::Leftovers`). */
export type ToolRemovePlan = RemovePlan & {
  leftovers: {
    launchers: string[];
    vars: string[];
    defaultManager: boolean;
    lineLinks: string[];
    neededBy: Tool[];
  };
};

// ------------------------------------------------- the other tools (phase 7)

/** `tool::ToolRelease` + `catalog::EntryState` (flattened). */
export type ToolEntry = {
  tool: Tool;
  version: string;
  name: string;
  url: string;
  file: string;
  date: string;
  channel: "lts" | "current" | "old" | "release" | "stable" | "mainline";
  lts: string | null;
  security: boolean;
  npm: string | null;
  size: number | null;
  sha256: string | null;
  md5?: string | null;
  /** Composer: the PHP the version needs, and the end of the support of an LTS. */
  minPhp?: string | null;
  until?: string | null;
} & (
  | { state: "installed"; active: boolean }
  | { state: "downloaded" }
  | { state: "available" }
);

export type ToolCatalogView = {
  entries: ToolEntry[];
  fetched_at: string | null;
  error: string | null;
  updates: UpdateHint[];
  packages: DownloadedPackage[];
};

export type ToolInstallPlan = {
  release: Omit<ToolEntry, "state" | "active">;
  dest: string;
  zip: string;
  zipReady: boolean;
  carryFrom: string | null;
};

export type ToolUpdatePlan = {
  tool: Tool;
  from: string;
  fromVersion: string;
  active: boolean;
  install: ToolInstallPlan;
  globals: string[];
};

export type ToolPaths = {
  npmCache: string;
  pnpmHome: string;
  pnpmStore: string;
  pnpmCache: string;
  pnpmState: string;
  /** Phase 14. */
  pipCache: string;
  pythonUserBase: string;
  uvCache: string;
  uvPython: string;
  uvTools: string;
  uvToolBin: string;
  /** Phase 19. */
  yarnCache: string;
  yarnGlobal: string;
  yarnBerry: string;
  yarnGlobalBin: string;
  bunHome: string;
  bunCache: string;
  bunGlobalBin: string;
  denoHome: string;
  denoCache: string;
  denoGlobalBin: string;
};

/** `python_project::Venv`: where the `home` of a venv points. */
export type Venv = {
  dir: string;
  home: string;
  version: string | null;
} & (
  | { kind: "line"; line: string }
  | { kind: "current" }
  | { kind: "patch"; name: string }
  | { kind: "other" }
  | { kind: "broken" }
);

// ------------------------------------------------------------------- the app

export const copyText = (text: string) => call<void>("copy_text", { text });

export type AccentMode = "brand" | "system";
/** `language`: "system" or a tag; `theme`: "system", "light" or "dark"
 * (phase 17; absent when they are the default). */
export type AppSettings = {
  schemaVersion: number;
  accent: AccentMode;
  language?: string;
  theme?: "system" | "light" | "dark";
  /** Phase 17: the order and the hidden cards of the dashboard. */
  dashboard?: { order?: string[]; hidden?: string[] };
  /** Phase 19: the default package manager (absent = Automatic). */
  node?: { packageManager?: PackageManagerId };
};

/** The managers that can be the default (Deno is not one). */
export type PackageManagerId = "pnpm" | "npm" | "yarn" | "bun";

export const inTauri = "__TAURI_INTERNALS__" in window;

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return invoke<T>(cmd, args);
  // `npm run dev` in a browser: sample data to check the layout. Removed
  // from the production build (import.meta.env.DEV is false there).
  if (import.meta.env.DEV) {
    const m = await import("./mock");
    return m.mockInvoke(cmd, args) as Promise<T>;
  }
  throw new Error("O Workbench precisa rodar dentro do app.");
}

export const getState = () => call<Snapshot>("get_state");
export const useVersion = (name: string) => call<Snapshot>("use_version", { name });
export const getAccent = () => call<Accent>("get_accent");
export const windowReady = () => call<number | null>("window_ready");
/** Shows the window, created hidden until the page paints. */
export const showWindow = () => call<null>("show_window");
export const getCatalog = (refresh: boolean, offline = false) =>
  call<CatalogView>("get_catalog", { refresh, offline });
export const getJobs = () => call<Job[]>("get_jobs");
export const installVersion = (name: string) => call<Job>("install_version", { name });
export const cancelJob = (id: number) => call<void>("cancel_job", { id });
export const retryJob = (id: number) => call<void>("retry_job", { id });
export const dismissJob = (id: number) => call<void>("dismiss_job", { id });
export const planUpdate = (name: string) => call<UpdatePlan | null>("plan_update", { name });
export const applyUpdate = (name: string, useNew: boolean, removeOld: boolean) =>
  call<Job>("apply_update", { name, useNew, removeOld });
export const planRemove = (name: string) => call<RemovePlan>("plan_remove", { name });
export const applyRemove = (name: string, keepPackage: boolean) =>
  call<void>("apply_remove", { name, keepPackage });
/** Deletes for good the downloaded package of a version. */
export const deletePackage = (key: Tool | "php", name: string) =>
  call<void>("delete_package", { key, name });
export const getToolCatalog = (tool: Tool, refresh: boolean, offline = false) =>
  call<ToolCatalogView>("get_tool_catalog", { tool, refresh, offline });
export const useToolVersion = (tool: Tool, name: string) =>
  call<Snapshot>("use_tool_version", { tool, name });
export const installToolVersion = (tool: Tool, name: string) =>
  call<Job>("install_tool_version", { tool, name });
export const planToolUpdate = (tool: Tool, name: string) =>
  call<ToolUpdatePlan | null>("plan_tool_update", { tool, name });
export const applyToolUpdate = (tool: Tool, name: string, useNew: boolean, removeOld: boolean) =>
  call<Job>("apply_tool_update", { tool, name, useNew, removeOld });
export const planToolRemove = (tool: Tool, name: string) =>
  call<ToolRemovePlan>("plan_tool_remove", { tool, name });
export const applyToolRemove = (tool: Tool, name: string, keepPackage: boolean) =>
  call<void>("apply_tool_remove", { tool, name, keepPackage });
export const openToolFolder = (tool: Tool, name: string) =>
  call<void>("open_tool_folder", { tool, name });
export const getToolPaths = () => call<ToolPaths>("get_tool_paths");

/** `tools::composer::ComposerInfo` (phase 18): no token, only kinds and hosts. */
export type ComposerInfo = {
  standing: { state: "missing" | "unmanaged" | "managed" | "no-current" };
  launchers: "ours" | "missing" | "other";
  home: string;
  cacheDir: string;
  cacheBytes: number;
  globals: { name: string; constraint: string }[];
  bins: string[];
  auth: { kind: string; host: string }[];
  authFile: boolean;
};
export const getComposerInfo = () => call<ComposerInfo>("get_composer_info");
export const openToolTerminal = (name: string, tool?: Tool) =>
  call<void>("open_tool_terminal", { name, tool: tool ?? null });
export const pythonVenvsUsing = (name: string) => call<Venv[]>("python_venvs_using", { name });
export const getAppSettings = () => call<AppSettings>("get_app_settings");
/** `null` is Automatic. */
export const setPackageManager = (manager: PackageManagerId | null) =>
  call<AppSettings>("set_package_manager", { manager });

/** `wb yarn which --json`: the Yarn that runs in a folder, and why. */
export type YarnWhich = {
  folder: string;
  choice?:
    | { kind: "yarn-path"; rc: string; script: string }
    | { kind: "pinned" | "same-major"; package: string; requested: string; version: string; dir: string }
    | { kind: "active"; version: string; dir: string };
  refusal?: { kind: "yarn-path-missing" | "other-manager" | "not-installed" | "invalid" | "no-version"; manager?: string; requested?: string; value?: string };
  message?: string;
};
export const yarnWhich = (dir: string) => call<YarnWhich>("yarn_which", { dir });
export const setAppSettings = (accent: AccentMode) =>
  call<AppSettings>("set_app_settings", { accent });
export const setLanguageSetting = (language: string) => call<AppSettings>("set_language", { language });
export const setThemeSetting = (theme: "system" | "light" | "dark") => call<AppSettings>("set_theme", { theme });
export const setDashboardSetting = (order: string[], hidden: string[]) =>
  call<AppSettings>("set_dashboard", { order, hidden });

export function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  if (!inTauri) {
    // Browser mode: the mock sends some events as window events.
    const h = (e: Event) => cb((e as CustomEvent<T>).detail);
    window.addEventListener(`mock:${event}`, h);
    return Promise.resolve(() => window.removeEventListener(`mock:${event}`, h));
  }
  return listen<T>(event, (e) => cb(e.payload));
}

/** Emitted by the app after any change (tray menu, window or dialog). */
export const onStateChanged = (cb: () => void) => on<null>("state-changed", () => cb());

/** The download/install queue changed (progress, a job ended). */
export const onJobsChanged = (cb: (jobs: Job[]) => void) => on<Job[]>("jobs-changed", cb);

/** Emitted when the Windows accent color or the light/dark mode changes. */
export const onAccentChanged = (cb: (a: Accent) => void) => on<Accent>("accent-changed", cb);

/** The app settings changed (the accent mode). */
export const onSettingsChanged = (cb: (s: AppSettings) => void) =>
  on<AppSettings>("settings-changed", cb);

/** The tray asks the open window to show a page ("Perfil do PHP…"). */
export const onNavigate = (cb: (page: string) => void) => on<string>("navigate", cb);
