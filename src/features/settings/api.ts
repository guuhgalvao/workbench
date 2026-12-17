// Ajustes: "Iniciar com o Windows", the terminal hook and the version of the
// app.
import { call } from "../../lib/api";
import type { Hunk } from "../php/api";

export type Autostart = (
  | { state: "off" }
  | { state: "on" }
  | { state: "other"; command: string }
) & { exe: string; key: string };

export type AppInfo = {
  version: string;
  root: string;
  test: boolean;
  last_open_ms: number | null;
  /** The language in use and the one of Windows (phase 17). */
  language: string;
  system_language: string;
};

export const getAutostart = () => call<Autostart>("get_autostart");
export const setAutostart = (on: boolean, replace: boolean) =>
  call<Autostart>("set_autostart", { on, replace });
export const getAppInfo = () => call<AppInfo>("get_app_info");

export type RootStatus =
  | { state: "unknown" | "same" }
  | { state: "moved" | "copied"; from: string }
  | { state: "other-pc"; from: string | null };
export type RootView = { root: string; integrated: string | null; status: RootStatus };
export const getRoot = () => call<RootView>("get_root");

/** `shell::HookStatus` (phase 22). */
export type HostState = {
  host: "powershell" | "pwsh";
  name: string;
  found: boolean;
  profile: string;
  exists: boolean;
  installed: boolean;
  current: boolean;
  policy: string;
  blocked: boolean;
  promptAfter: boolean;
};
export type HookStatus = { script: string; scriptState: "missing" | "current" | "outdated"; hosts: HostState[] };
export type HookAction = "install" | "remove";
export type HookPlan = {
  profiles: { host: HostState["host"]; name: string; path: string; changed: boolean; hunks: Hunk[] }[];
  writesScript: boolean;
  script: string;
  changed: boolean;
  check: string;
};

export const getShellHook = () => call<HookStatus>("get_shell_hook");
export const planShellHook = (action: HookAction, host: HostState["host"]) =>
  call<HookPlan>("plan_shell_hook", { action, host });
export const applyShellHook = (action: HookAction, host: HostState["host"], check: string) =>
  call<void>("apply_shell_hook", { action, host, check });
