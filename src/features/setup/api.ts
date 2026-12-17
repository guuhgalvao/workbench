// "Começar do zero" (phase 23): the types and calls of the assistant.
import { call, type Job } from "../../lib/api";

export type Item =
  | "php"
  | "composer"
  | "node"
  | "pnpm"
  | "yarn"
  | "bun"
  | "deno"
  | "python"
  | "uv"
  | "java"
  | "git"
  | "sqlite"
  | "nginx"
  | "share"
  | "mysql"
  | "postgresql"
  | "postgis"
  | "mailpit";

export type Pick = { item: Item; version?: string };

export type Request = {
  picks: Pick[];
  integrate: boolean;
  autostart: boolean;
  dns: boolean;
  https: boolean;
};

export type Detected = {
  item: Item;
  folder: string;
  version: string | null;
  source: "system-path" | "user-path" | "laragon";
};

export type SetupView = {
  needed: boolean;
  running: boolean;
  realRoot: boolean;
  items: { item: Item; requires: Item | null }[];
  found: Detected[];
  suggested: Pick[];
  stopped: { request: Request; failed?: { message: string } } | null;
};

export type SetupPlan = {
  request: Request;
  added: { item: Item; neededBy: Item }[];
  steps: unknown[];
  downloads: { item: Item; version: string | null; installed: boolean; problem: string | null }[];
  factsAdmin: boolean;
  needsPassword: boolean;
  /** With Node: the policy of PowerShell that keeps npm.ps1 from running. */
  scriptsBlocked: string | null;
};

/** What the person runs (no administrator) for npm.ps1 to run. */
export const SCRIPTS_COMMAND = "Set-ExecutionPolicy -Scope CurrentUser RemoteSigned";

export const getSetup = () => call<SetupView>("get_setup");
export const planSetup = (request: Request) => call<SetupPlan>("plan_setup", { request });
export const startSetup = (request: Request, password: string | null) =>
  call<Job>("start_setup", { request, password });
export const newSetupPassword = () => call<string>("new_setup_password");
export const finishSetup = () => call<void>("finish_setup");
export const discardSetup = () => call<void>("discard_setup");
