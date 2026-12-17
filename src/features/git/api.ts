// The user's Git (phase 18): the config, the settings of Workbench, the global
// ignore file and the SSH keys. A plan carries only the masked diff of a file;
// "apply" writes the plan the app is holding.
import { call } from "../../lib/api";
import type { Hunk } from "../php/api";

/** `git::Origin`. */
export type Origin = "global" | "workbench" | "other";

/** `git::KeyState`: one key of the screen. */
export type KeyState = {
  key: string;
  effective: string | null;
  origin: Origin | null;
  global: string | null;
  workbench: string | null;
  choices: string[] | null;
};

/** `git::ConfigView`. */
export type ConfigView = {
  keys: KeyState[];
  credentialHelpers: string[];
  sslBackend: string | null;
  excludesFile: string | null;
  globalPath: string;
  workbenchPath: string;
  sshWindows: boolean;
};

/** `git::SshKey`: only what the public half says. */
export type SshKey = {
  name: string;
  publicPath: string;
  kind: string;
  comment: string;
  fingerprint: string | null;
  privateExists: boolean;
};

export type AgentStatus = { installed: boolean; running: boolean; automatic: boolean };

export type GitUserView = {
  gitInstalled: boolean;
  config: ConfigView | null;
  ignorePath: string;
  ignorePatterns: string[];
  keys: SshKey[];
  sshDir: string;
  agent: AgentStatus;
  systemConfigMissing: boolean;
  testProfile: boolean;
};

export type ConfigChange = { key: string; value: string | null };

/** What the dialog confirms: the masked diff and where it is written. */
export type GitPlan = {
  path: string;
  changed: boolean;
  exists: boolean;
  hunks: Hunk[];
  backup: string;
  kind: "config" | "ignore" | "settings";
};

export const getGitUser = () => call<GitUserView>("get_git_user");
export const planGitConfig = (scope: "global" | "workbench", changes: ConfigChange[]) =>
  call<GitPlan>("plan_git_config", { scope, changes });
export const planGitIgnore = (add: string[], remove: string[]) => call<GitPlan>("plan_git_ignore", { add, remove });
export const planGitRepair = () => call<GitPlan>("plan_git_repair");
export const applyGitPlan = () => call<null>("apply_git_plan");
export const cancelGitPlan = () => call<null>("cancel_git_plan");
export const gitSshNew = (name: string, comment: string) => call<boolean>("git_ssh_new", { name, comment });
export const gitSshAdd = (name: string) => call<boolean>("git_ssh_add", { name });
export const copyGitPublicKey = (name: string) => call<null>("copy_git_public_key", { name });
export const openSshFolder = () => call<null>("open_ssh_folder");

/** The OpenSSH of Windows, as `core.sshCommand` is written. */
export const WINDOWS_SSH = "C:/Windows/System32/OpenSSH/ssh.exe";
/** The script that turns the ssh-agent service of Windows on (elevated, by the user). */
export const SSH_AGENT_SCRIPT = "wb admin run ssh-agent --apply";
