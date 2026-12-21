// Projetos and Novo projeto (phase 13): the list, the dev command, the new
// project and the deletion of a project.
import { call, type Job, type PackageManagerId, type Venv } from "../../lib/api";
import type { Engine } from "../databases/api";
import type { Hunk } from "../php/api";

/** `newproject::Step`. */
export type NewStep =
  | "create"
  | "download"
  | "discover"
  | "database"
  | "env"
  | "key"
  | "migrate"
  | "front"
  | "move"
  | "site"
  | "verify";

/** The steps of "Excluir projeto" (`projects::delete`). */
export type DeleteStep = "unshare" | "drop-database" | "deps" | "trash-folder" | "unsite" | "trash-files";

export type NewKind = "blank" | "laravel" | "wordpress" | "next" | "expo" | "vite";
export type NewKit = "react" | "vue" | "svelte" | "livewire";

/** `newproject::Request`. */
export type NewRequest = {
  name: string;
  kind: NewKind;
  kit?: NewKit | null;
  php?: string | null;
  db?: Engine | null;
  /** A Laravel with SQLite chosen: refused without pdo_sqlite. */
  sqlite?: boolean;
  node?: string | null;
  pnpm: boolean;
  /** Phase 19: the package manager; it wins over `pnpm`. */
  manager?: PackageManagerId | null;
  lang?: string | null;
  ignorePcntl: boolean;
  html: boolean;
  /** An app: Vite react-ts, vue-ts, svelte-ts; Expo default, blank-typescript, tabs. */
  template?: string | null;
};

/** `newproject::Plan`. */
export type NewPlan = {
  request: NewRequest;
  folder: string;
  staging: string;
  url: string;
  /** The scaffolder an app runs (pnpm create …, npm exec …). */
  command: string | null;
  template: string | null;
  php: { version: string; line: string } | null;
  phpChoice: string;
  package: string | null;
  node: string | null;
  nodeVersion: string | null;
  database: string | null;
  env: [string, string][];
  steps: NewStep[];
  resume: boolean;
  done: NewStep[];
  problems: string[];
};

/** `newproject::Journal`: a job left in tmp\staging. */
export type NewJournal = {
  request: NewRequest;
  started: string;
  done: NewStep[];
  database?: { engine: Engine; database: string; user: string; port: number } | null;
  failed?: { step: NewStep; message: string } | null;
};

export const planNewProject = (request: NewRequest) => call<NewPlan>("plan_new_project", { request });
export const startNewProject = (request: NewRequest, password: string | null) =>
  call<Job>("start_new_project", { request, password });
export const resumeNewProject = (name: string, password: string | null) =>
  call<Job>("resume_new_project", { name, password });
export const discardNewProject = (name: string) =>
  call<NewJournal["database"]>("discard_new_project", { name });
export const getNewProjects = () => call<NewJournal[]>("get_new_projects");

/** `projects::Project` (02/12/2026): a project of www or apps. */
export type Project = {
  name: string;
  folder: string;
  location: "www" | "apps";
  kind: string;
  version: string | null;
  site: { name: string; url: string; php: string | null } | null;
  node: {
    wants: string;
    file: string;
    installed: string | null;
    installedName: string | null;
    understood: boolean;
  } | null;
  /** Phase 14: the Python of a Python folder (or one with a venv). */
  python: {
    wants: string | null;
    file: string | null;
    installed: string | null;
    installedName: string | null;
    understood: boolean;
    venvs: Venv[];
  } | null;
  /** Phase 20: the JDK a Gradle, Maven or Android project asks for. */
  java: {
    /** `17` or `17+`. */
    wants: string | null;
    file: string | null;
    source: "java-version" | "sdkmanrc" | "tool-versions" | "toolchain" | "source-compatibility" | "agp" | "react-native" | null;
    unknown: string | null;
    gradle: string | null;
    installed: string | null;
    installedName: string | null;
  } | null;
  packageManager: string | null;
  scripts: string[];
  devCommand: string | null;
  database: string | null;
  git: { branch: string; changed: number } | null;
  /** The Compose file at the root (`compose.yaml`...), by its name only. */
  compose: string | null;
  /** Unix seconds. */
  modified: number | null;
  /** What to look at, the problems first. */
  issues: ProjectIssue[];
  /** Phase 22: what the folder asks a version of. */
  versions: VersionEntry[];
};

export type Runtime = "php" | "node" | "python" | "java" | "bun" | "deno";

/** `projects::versions::Entry`. */
export type VersionEntry = {
  runtime: Runtime;
  /** As written. */
  raw: string;
  file: string;
  /** `workbench`, `site`, `require-php`, `php-version`, `nvmrc`… */
  source: string;
  understood: boolean;
  version: string | null;
  dir: string | null;
};

/** `versions::PinPlan`: the change of `.workbench.json`, nothing written. */
export type PinPlan = { file: string; exists: boolean; noop: boolean; diff: Hunk[]; after: string };
export type PinChanges = Partial<Record<Runtime, string | null>>;

export const planProjectPin = (dir: string, changes: PinChanges) =>
  call<PinPlan>("plan_project_pin", { dir, changes });
export const applyProjectPin = (dir: string, changes: PinChanges, expected: string) =>
  call<void>("apply_project_pin", { dir, changes, expected });

/** `projects::Issue`: `detail` is plain data, parts split by `|`. */
export type ProjectIssue = {
  code:
    | "git-changes"
    | "node-missing"
    | "node-not-understood"
    | "lockfiles-multiple"
    | "yarn-version-missing"
    | "php-missing"
    | "bun-version-missing"
    | "deno-version-missing"
    | "workbench-json-invalid"
    | "workbench-json-outside-range"
    | "workbench-json-differs"
    | "site-php-workbench-json"
    | "yarn-missing"
    | "bun-missing"
    | "deno-missing"
    | "python-missing"
    | "python-not-understood"
    | "venv-on-current"
    | "venv-on-patch"
    | "venv-broken"
    | "java-missing"
    | "java-not-active"
    | "java-not-understood"
    | "java-gradle-incompatible"
    | "site-root-missing"
    | "site-php-missing"
    | "site-domain-duplicate"
    | "site-bad-name";
  detail: string;
};

export const getProjects = () => call<Project[]>("get_projects");
export const openProjectFolder = (dir: string) => call<void>("open_project_folder", { dir });
export const openProjectCode = (dir: string) => call<void>("open_project_code", { dir });
export const runProjectDev = (dir: string) => call<void>("run_project_dev", { dir });
/** `docker compose up -d` (`up`) or `docker compose stop`, in a terminal. */
export const runProjectCompose = (dir: string, up: boolean) => call<void>("run_project_compose", { dir, up });

/** `projects::delete::DeletePlan` (02/12/2026). */
export type DeletePlan = {
  name: string;
  folder: string;
  location: "www" | "apps";
  kind: string;
  bytes: number;
  deps: string[];
  depsBytes: number;
  site: string | null;
  siteEntry: boolean;
  siteFiles: string[];
  logs: string[];
  shared: boolean;
  database: {
    engine: Engine;
    name: string;
    user: string | null;
    userSharedWith: string | null;
    /** null: the server could not be asked (stopped, no password). */
    exists: boolean | null;
  } | null;
  /** A database of the .env that is not Workbench's: it stays. */
  databaseKept: { label: string; reason: "app" | "remote" | "other-port" | "system" | "shared" | "engine" | "sqlite-file"; detail: string } | null;
  problems: string[];
};

export type DeleteOptions = {
  database: boolean;
  backup: boolean;
  dbUser: boolean;
  siteConfig: boolean;
  logs: boolean;
};

export const planProjectDelete = (dir: string) => call<DeletePlan>("plan_project_delete", { dir });
export const startProjectDelete = (dir: string, options: DeleteOptions, password: string | null) =>
  call<Job>("start_project_delete", { dir, options, password });
export const setProjectNode = (dir: string, version: string) =>
  call<string | null>("set_project_node", { dir, version });

export const openProjectTerminal = (dir: string, name: string | null) =>
  call<void>("open_project_terminal", { dir, name });
