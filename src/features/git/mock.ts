// Sample data for `npm run dev`: the Git page (phase 18). Loaded by lib/mock.ts.
import { root, UNHANDLED, wait, emptyRoot } from "../../lib/mock";
import type { ConfigChange, GitPlan, GitUserView, KeyState } from "./api";

const choices: Record<string, string[]> = {
  "core.autocrlf": ["true", "input", "false"],
  "pull.rebase": ["true", "false"],
  "gpg.format": ["ssh"],
  "commit.gpgSign": ["true", "false"],
};
const state: Record<string, { global?: string; workbench?: string }> = {
  "user.name": { global: "Dev Example" },
  "user.email": { global: "dev@example.com" },
  "init.defaultBranch": { workbench: "master" },
  "core.autocrlf": { workbench: "true" },
  "core.editor": { workbench: "code --wait" },
  "pull.rebase": { workbench: "false" },
};
const keys = [
  "user.name", "user.email", "init.defaultBranch", "core.autocrlf", "core.editor",
  "pull.rebase", "core.sshCommand", "gpg.format", "user.signingKey", "commit.gpgSign",
];
let patterns = [".idea/", ".vscode/", "*.log", "Thumbs.db"];
let sshKeys = [
  {
    name: "id_ed25519",
    publicPath: "%USERPROFILE%\\.ssh\\id_ed25519.pub",
    kind: "ssh-ed25519",
    comment: "dev@example.com",
    fingerprint: "SHA256:qZ0Hk3m4o0p2s1yTqQ6mP5Gx9vXr2cLwEJd8aN1uYbA",
    privateExists: true,
  },
];
let pending: (() => void) | null = null;

function keyStates(): KeyState[] {
  return keys.map((key) => {
    const s = state[key] ?? {};
    return {
      key,
      effective: s.global ?? s.workbench ?? null,
      origin: s.global !== undefined ? "global" : s.workbench !== undefined ? "workbench" : null,
      global: s.global ?? null,
      workbench: s.workbench ?? null,
      choices: choices[key] ?? null,
    };
  });
}

function view(): GitUserView {
  const ssh = state["core.sshCommand"]?.global ?? "";
  return {
    gitInstalled: true,
    config: {
      keys: keyStates(),
      credentialHelpers: ["manager"],
      sslBackend: "schannel",
      excludesFile: null,
      globalPath: "%USERPROFILE%\\.gitconfig",
      workbenchPath: `${root}\\etc\\git\\gitconfig`,
      sshWindows: /system32[\\/]openssh/i.test(ssh),
    },
    ignorePath: "%USERPROFILE%\\.config\\git\\ignore",
    ignorePatterns: patterns,
    keys: sshKeys,
    sshDir: "%USERPROFILE%\\.ssh",
    agent: { installed: true, running: false, automatic: false },
    systemConfigMissing: false,
    testProfile: false,
  };
}

function plan(kind: GitPlan["kind"], path: string, added: string[], removed: string[]): GitPlan {
  return {
    path,
    changed: added.length + removed.length > 0,
    exists: true,
    backup: `${root}\\data\\backup\\20261208-120000-${kind === "ignore" ? "git-ignore" : "gitconfig"}`,
    kind,
    hunks: [
      {
        old_start: 1,
        new_start: 1,
        lines: [
          { kind: "same", text: "[user]" },
          ...removed.map((text) => ({ kind: "removed" as const, text })),
          ...added.map((text) => ({ kind: "added" as const, text })),
          { kind: "same", text: "[url \"***\"]" },
          { kind: "same", text: "\tinsteadof = ***" },
        ],
      },
    ],
  };
}

export async function gitMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_git_user":
      await wait(150);
      return emptyRoot ? { ...view(), gitInstalled: false, keys: [] } : view();
    case "plan_git_config": {
      await wait(250);
      const changes = args?.changes as ConfigChange[];
      const scope = (args?.scope as "global" | "workbench") ?? "global";
      const added: string[] = [];
      const removed: string[] = [];
      for (const c of changes) {
        const old = state[c.key]?.[scope];
        const name = c.key.split(".")[1];
        if (old !== undefined) removed.push(`\t${name} = ${old}`);
        if (c.value !== null) added.push(`\t${name} = ${c.value}`);
      }
      pending = () => {
        for (const c of changes) {
          const s = (state[c.key] ??= {});
          if (c.value === null) delete s[scope];
          else s[scope] = c.value;
        }
      };
      return plan("config", scope === "global" ? "%USERPROFILE%\\.gitconfig" : `${root}\\etc\\git\\gitconfig`, added, removed);
    }
    case "plan_git_ignore": {
      await wait(200);
      const add = (args?.add as string[]).filter((p) => !patterns.includes(p));
      const remove = (args?.remove as string[]).filter((p) => patterns.includes(p));
      pending = () => {
        patterns = [...patterns.filter((p) => !remove.includes(p)), ...add];
      };
      return plan("ignore", "%USERPROFILE%\\.config\\git\\ignore", add, remove);
    }
    case "plan_git_repair":
      await wait(200);
      pending = null;
      return { ...plan("settings", `${root}\\etc\\git\\gitconfig`, ["\tautocrlf = true"], []), exists: false };
    case "apply_git_plan":
      await wait(300);
      pending?.();
      pending = null;
      return null;
    case "cancel_git_plan":
      pending = null;
      return null;
    case "git_ssh_new": {
      await wait(900);
      const name = args?.name as string;
      sshKeys = [
        ...sshKeys,
        {
          name,
          publicPath: `%USERPROFILE%\\.ssh\\${name}.pub`,
          kind: "ssh-ed25519",
          comment: args?.comment as string,
          fingerprint: "SHA256:Nw1r0yP7mH2eK9sT4uVbXc3dFgJ5LqA8oZ6iM0nRkEw",
          privateExists: true,
        },
      ];
      return true;
    }
    case "git_ssh_add":
      throw new Error("the ssh-agent service of Windows is not running");
    case "copy_git_public_key":
    case "open_ssh_folder":
      return null;
    default:
      return UNHANDLED;
  }
}
