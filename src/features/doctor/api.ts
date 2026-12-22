// The checks of the Diagnóstico and the fixes it offers (plan and apply).
import { call } from "../../lib/api";
import type { ApplyAllPlan, Hunk } from "../php/api";

/** `profile::Deviation`. */
export type Deviation =
  | { kind: "ini-missing" }
  | { kind: "missing-extension"; name: string }
  | { kind: "missing-zend-extension"; name: string }
  | { kind: "built-in-zend-extension"; name: string }
  | { kind: "value-differs"; key: string; expected: string; found: string | null }
  | { kind: "should-be-commented"; key: string; value: string }
  | { kind: "extra-extension"; name: string }
  | { kind: "override-setting"; key: string; value: string; profile: string | null }
  | { kind: "override-extension"; name: string; on: boolean };

export type Fix = "add-current-to-user-path" | "integrate" | "migrate-nvm" | "migrate-layout" | "migrate-composer" | "repair-git" | "repair-root" | "integrate-root-here";

export type Check =
  | "builds"
  | "junction"
  | "system-path"
  | "conflicts"
  | "user-path"
  | "composer-home"
  | "composer"
  | "git"
  | "vc-runtime"
  | "profile"
  | "node"
  | "python"
  | "java"
  | "sqlite"
  | "services"
  | "web";

export type Finding = {
  code: string;
  check: Check;
  severity: "error" | "warning" | "info";
  message: string;
  subject?: string;
  deviation?: Deviation;
  hint?: string;
  fixes?: Fix[];
};

export type CheckState = "ok" | "warning" | "error";

export type CheckStatus = {
  check: Check;
  state: CheckState;
  detail?: string;
  findings: Finding[];
};

export type EnvKey = { hive: "HKCU" | "HKLM"; subkey: string };
export type EnvValue = { kind: "REG_SZ" | "REG_EXPAND_SZ"; raw: string };

export type PathEdit = {
  key: EnvKey;
  current: EnvValue;
  new: EnvValue;
  added: string[];
  /** Obsolete entries of an earlier integration, replaced in place: [old, new]. */
  replaced: [string, string][];
};

export type ComposerHomeState =
  | { state: "missing" }
  | { state: "ours"; value: EnvValue }
  | { state: "other"; value: EnvValue };

export type JunctionPlan =
  | { state: "present"; target: string }
  | { state: "create"; default: string; candidates: string[] }
  | { state: "no-builds" }
  | { state: "broken"; link: unknown };

export type SystemConflict = { kind: "php" | "composer" | "node" | "git" | "yarn" | "java"; entry: string };

/** `integration::VarPlan`: a pnpm variable. */
export type VarPlan = { name: string; ours: string } & (
  | { state: "missing" }
  | { state: "ours"; value: EnvValue }
  /** The place the Workbench used before: replaced in place. */
  | { state: "obsolete"; value: EnvValue }
  | { state: "other"; value: EnvValue }
);

export type IntegratePlan = {
  path_exists: boolean;
  path: PathEdit;
  composer_home: ComposerHomeState;
  /** A Composer of the Workbench is installed. */
  composer: boolean;
  junction: JunctionPlan;
  vars: VarPlan[];
  node_junction: JunctionPlan;
  pnpm_junction: JunctionPlan;
  mysql_junction: JunctionPlan;
  mailpit_junction: JunctionPlan;
  nginx_junction: JunctionPlan;
  postgres_junction: JunctionPlan;
  yarn_junction: JunctionPlan;
  /** The launchers of `binyarn` are written too. */
  yarn_launchers: boolean;
  bun_junction: JunctionPlan;
  deno_junction: JunctionPlan;
  python_junction: JunctionPlan;
  uv_junction: JunctionPlan;
  composer_junction: JunctionPlan;
  git_junction: JunctionPlan;
  java_junction: JunctionPlan;
  sqlite_junction: JunctionPlan;
  system_path: SystemConflict[];
};

export type PathRemoval = { key: EnvKey; current: EnvValue; new: EnvValue; removed: string[] };

/** `nvm::MigratePlan`. */
export type MigratePlan = {
  moves: { from: string; to: string; link: boolean }[];
  userVars: [string, EnvValue][];
  pathExists: boolean;
  path: PathRemoval;
  pnpmKept: string | null;
  systemLeft: string[];
  blocked: string[];
};

export type FixPlan =
  | { fix: "add-current-to-user-path"; plan: PathEdit; noop: boolean; backup_dir: string }
  | {
      fix: "integrate";
      plan: IntegratePlan;
      noop: boolean;
      backup_dir: string;
      composer_home: string;
      current_link: string;
    }
  | {
      fix: "migrate-nvm";
      plan: MigratePlan;
      noop: boolean;
      backup_dir: string;
      archive_dir: string;
      system_script: string;
    }
  | { fix: "migrate-layout"; plan: LayoutPlan; noop: boolean; backup_dir: string }
  | { fix: "repair-root"; plan: RepairPlan; noop: boolean; backup_dir: string }
  | { fix: "migrate-composer"; plan: ComposerMigratePlan | null; noop: boolean; backup_dir: string }
  | { fix: "repair-git"; path: string; hunks: Hunk[]; include_in: string | null; noop: boolean; backup_dir: string };

/** `tools::composer::MigratePlan` (phase 18): the loose composer.phar to move. */
export type ComposerMigratePlan = {
  phar: string;
  version: string;
  sha256: string;
  dest: string;
  launchers: string[];
  backup: string;
};

/** `layout_migrate::LayoutPlan` (phase 16): the old places of data and tmp. */
export type LayoutPlan = {
  moves: { from: string; to: string }[];
  conflicts: { from: string; to: string }[];
  temp_files: string[];
  vars: VarPlan[];
  npmrc: { path: string }[];
  profile: ProfileKey[];
  profile_kept: ProfileKey[];
  apply_all: ApplyAllPlan | null;
};

export type ProfileKey = { key: string; value: string; new: string };

export type FixResult = { backup: string | null };

export const runDoctor = () => call<CheckStatus[]>("doctor");
/** The conflicts only (quick: no PHP, no Nginx), as `wb conflicts`. */
export const getConflicts = () => call<Finding[]>("get_conflicts");
export const planFix = (fix: Fix) => call<FixPlan>("plan_fix", { fix });
export const applyFix = (fix: Fix, version: string | null, replaceComposerHome: boolean) =>
  call<FixResult>("apply_fix", { fix, version, replaceComposerHome, replaceOthers: replaceComposerHome });

/** A step that needs administrator (phase 23). The option names are the ones
 *  of the core (`admin::Options`). */
export type AdminRequest = {
  action: string;
  options?: { service?: string; restore_acl?: boolean; entries?: string[]; cli?: string };
};
export type AdminView = { output: string; ok: boolean };
export const planAdmin = (r: AdminRequest) => call<AdminView>("plan_admin", r);
/** `null`: the prompt of Windows was refused and nothing changed. */
export const applyAdmin = (r: AdminRequest) => call<AdminView | null>("apply_admin", r);

/** `root_repair::RepairPlan` (phase 23): a moved or copied root. */
export type RepairPlan = {
  from: string;
  to: string;
  links: { link: string; from: string; to: string }[];
  files: { path: string; hunks: Hunk[] }[];
  pips: string[];
  vars: { name: string; before: { raw: string }; after: { raw: string } }[];
  run: string | null;
  pep514Tags: string[];
  profile: { profiles: { host: string; path: string; hunks: Hunk[] }[] } | null;
  followups: { code: string; subject: string }[];
  record: boolean;
  running: string[];
};
