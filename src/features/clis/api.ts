// Types and calls of the screen "CLIs" (phase 25): `workbench_core::clis`.
import { call, type Job } from "../../lib/api";

export type CliOrigin = "workbench" | "npm" | "system" | "user" | "alias";

export type CliFound = {
  id: string;
  path: string;
  origin: CliOrigin;
  /** Null: not read (unknown). */
  version: string | null;
  onPath: boolean;
  /** The one a new terminal runs. */
  first: boolean;
};

export type CliInstalled = { version: string; name: string; dir: string; active: boolean };

export type CliView = {
  id: string;
  label: string;
  link: string;
  managed: boolean;
  installed: CliInstalled | null;
  pathEntry: string | null;
  pathOk: boolean;
  found: CliFound[];
  account: boolean;
  accountNetwork: boolean;
  /** The newest version of one only detected can be looked for. */
  latest: boolean;
};

export type AccountState = "signed-in" | "signed-out" | "not-asked" | "none" | "failed";
export type AccountView = { id: string; state: AccountState; identity: string | null };

export type CliRelease = { version: string; file: string; url: string; date: string };
export type CliCatalog = {
  id: string;
  releases: CliRelease[];
  fetchedAt: string | null;
  refreshError: string | null;
};

/** The newest version of one only detected; `version` null: never looked for. */
export type CliLatest = { id: string; version: string | null; fetchedAt: string | null; refreshError: string | null };

/** Docker, only detected (phase 25). */
export type DockerStatus = {
  context: string | null;
  endpoint: { kind: "local"; pipe: string } | { kind: "remote"; scheme: string } | { kind: "unknown" };
  engine: { state: "running"; version: string | null } | { state: "stopped" | "notAsked" | "unknown" };
  compose: string | null;
};

/** `clis::unpath::UnpathPlan`: another copy out of the PATH (only its folder's entry). */
export type UnpathRefusal =
  | "notManaged"
  | "notInstalled"
  | "notACopy"
  | "ofWorkbench"
  | "alias"
  | "npm"
  | "notOnPath"
  | "shared";
export type UnpathPlan = {
  id: string;
  copy: string;
  folder: string;
  user: { current: { raw: string }; new: { raw: string }; removed: string[] };
  /** The system PATH entries: the elevated `cli-system` action. */
  system: string[];
  others: string[];
  refusal: UnpathRefusal | null;
};

export type CliRemovePlan = { id: string; installed: CliInstalled; link: string; packages: string[] };

export const getClis = () => call<CliView[]>("get_clis");
export const getCliAccount = (id: string, network: boolean) => call<AccountView>("get_cli_account", { id, network });
export const getCliCatalog = (id: string, refresh: boolean) => call<CliCatalog>("get_cli_catalog", { id, refresh });
export const getCliLatest = (id: string, refresh: boolean) => call<CliLatest>("get_cli_latest", { id, refresh });
export const getDocker = () => call<DockerStatus | null>("get_docker");
export const installCli = (id: string, version: string | null) => call<Job>("install_cli", { id, version });
export const updateCli = (id: string) => call<Job | null>("update_cli", { id });
export const planCliRemove = (id: string) => call<CliRemovePlan>("plan_cli_remove", { id });
export const applyCliRemove = (id: string, deletePackage: boolean) =>
  call<null>("apply_cli_remove", { id, deletePackage });
export const openCliLink = (id: string) => call<null>("open_cli_link", { id });
export const openCliFolder = (id: string, path: string) => call<null>("open_cli_folder", { id, path });
export const planCliUnpath = (id: string, path: string) => call<UnpathPlan>("plan_cli_unpath", { id, path });
export const applyCliUnpath = (id: string, path: string, expected: string) =>
  call<null>("apply_cli_unpath", { id, path, expected });
export const openAppsSettings = () => call<null>("open_apps_settings");
