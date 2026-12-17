// PHP (phases 5 and 6): build details, extensions, php.ini edits and the
// editable profile with the per-build overrides.
import { call, type NotApplied, type PeclItem } from "../../lib/api";
import type { Deviation } from "../doctor/api";

export type ExtensionStatus = {
  name: string;
  file: string;
  kind: "regular" | "zend" | "pecl";
  state: "enabled" | "built-in" | "built-in-with-line" | "missing";
};

export type BuildReport = {
  ini: string;
  ini_exists: boolean;
  extensions: ExtensionStatus[];
  extra: string[];
  deviations: Deviation[];
};

export type BuildDetails = {
  name: string;
  dir: string;
  ini: string;
  report: BuildReport | null;
  report_error: string | null;
};

export type ExtInfo = {
  name: string;
  profile: boolean;
  zend: boolean;
  state: "enabled" | "disabled" | "built-in" | "broken" | "unavailable";
  /** Turned on or off by the build's override (null: follows the profile). */
  override: boolean | null;
};

export type ExtensionsView = {
  name: string;
  version: string;
  extensions: ExtInfo[];
  profile_error: string | null;
};

export type DiffLine = { kind: "same" | "added" | "removed"; text: string };
export type Hunk = { old_start: number; new_start: number; lines: DiffLine[] };

export type IniEdit = {
  build: string;
  ini: string;
  label: string;
  hunks: Hunk[];
  not_applied: NotApplied[];
  dropped: Deviation[];
  dropped_extensions: string[];
  pecl: PeclItem[];
  /** The change of the build's override written with the php.ini. */
  override: OverrideChange | null;
};

/** `overrides::OverrideChange`. */
export type OverrideChange = { build: string; path: string; hunks: Hunk[]; trashed: boolean };

/** `overrides::Item`. */
export type Item = { kind: "setting" | "extension"; name: string };

export type IniAction =
  | { kind: "toggle"; ext: string; on: boolean }
  | { kind: "apply-profile" }
  | { kind: "override-reset"; item: Item };

export type EditOutcome = {
  backup_dir: string | null;
  bak_file: string | null;
  warnings: string[];
};

/** `profile_edit::Draft`: what the profile screen edits. */
export type Draft = {
  settings: Record<string, string>;
  extensions: string[];
  commentOut: string[];
};

export type SettingKind = "size" | "seconds" | "number" | "bool" | "choice" | "text";
export type Known = { key: string; kind: SettingKind; choices: string[] };

export type Available = {
  name: string;
  in_profile: boolean;
  kind: "regular" | "pecl" | "zend";
  builds: string[];
};

export type Issue = { key: string; level: "error" | "warning"; code: string; message: string };

export type OverrideView = { build: string; version: string; items: Deviation[] };

export type ProfileView = {
  path: string;
  draft: Draft;
  paths: Record<string, string>;
  pecl: { name: string; version: string; urlTemplate?: string }[];
  zend: { name: string; builtInFrom?: string; note?: string }[];
  extension_name_by_version: Record<string, Record<string, string>>;
  known: Known[];
  available: Available[];
  overrides: OverrideView[];
  issues: Issue[];
  defaults: Record<string, string>;
  builds: { name: string; version: string; active: boolean }[];
};

export type Replaced = { build: string; item: Item; value: string };

export type ProfileSave = {
  path: string;
  hunks: Hunk[];
  issues: Issue[];
  changed: Item[];
  replaced: Replaced[];
  overrides: OverrideChange[];
  pending_builds: string[];
};

export type SaveOutcome = { backup_dir: string };

export type ApplyAllPlan = { save: ProfileSave; builds: IniEdit[] };

export type BuildResult = {
  build: string;
  unchanged: boolean;
  outcome: EditOutcome | null;
  error: string | null;
};

export type ApplyAllOutcome = { backup_dir: string; builds: BuildResult[] };

export type MigrationBuild = {
  build: string;
  version: string;
  settings: [string, string][];
  extensions: [string, boolean][];
  skipped: Deviation[];
  change: OverrideChange | null;
};

export const getBuildDetails = (name: string) => call<BuildDetails>("get_build_details", { name });
export const openFolder = (name: string) => call<void>("open_folder", { name });
export const editIni = (name: string) => call<void>("edit_ini", { name });
export const openTerminal = (name: string) => call<void>("open_terminal", { name });
export const getExtensions = (name: string) => call<ExtensionsView>("get_extensions", { name });
export const planIniEdit = (name: string, action: IniAction) =>
  call<IniEdit>("plan_ini_edit", { name, action });
export const applyIniEdit = (name: string) => call<EditOutcome>("apply_ini_edit", { name });
export const getProfile = () => call<ProfileView>("get_profile");
export const checkProfileDraft = (draft: Draft) => call<Issue[]>("check_profile_draft", { draft });
export const planProfileSave = (draft: Draft) => call<ProfileSave>("plan_profile_save", { draft });
export const applyProfileSave = () => call<SaveOutcome>("apply_profile_save");
export const planProfileApplyAll = (draft: Draft) =>
  call<ApplyAllPlan>("plan_profile_apply_all", { draft });
export const planPromote = (name: string, item: Item) =>
  call<ApplyAllPlan>("plan_promote", { name, item });
export const applyProfileApplyAll = () => call<ApplyAllOutcome>("apply_profile_apply_all");
export const planMigration = () => call<MigrationBuild[]>("plan_migration");
export const applyMigration = () => call<string | null>("apply_migration");
