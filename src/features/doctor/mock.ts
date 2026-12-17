// Sample data for `npm run dev`: the Diagnóstico screen and its fixes. Loaded
// by lib/mock.ts, only in a plain browser.
import { active, names, root, setUserPathOk, UNHANDLED, userPathOk, emptyRoot } from "../../lib/mock";
import type { CheckStatus, Finding, FixPlan } from "./api";

/** What gets in the way, as the quick scan of `wb conflicts` finds it. */
function conflicts(): Finding[] {
  const found = (code: string, severity: Finding["severity"], subject: string): Finding => ({
    code,
    check: "conflicts",
    severity,
    subject,
    message: `${code}: ${subject}`,
  });
  return [
    found("conflict-windows-service", "warning", "W3SVC"),
    found("conflict-path-shadowed", "warning", "C:\\Users\\dev\\AppData\\Local\\pnpm\\pnpm.exe"),
    found("conflict-scoop", "info", "C:\\Users\\dev\\scoop"),
  ];
}

function doctor(): CheckStatus[] {
  const ok = (check: CheckStatus["check"], detail?: string): CheckStatus => ({
    check,
    state: "ok",
    detail,
    findings: [],
  });
  const n83 = names[2]?.[0] ?? "";
  return [
    ok("builds", "6"),
    ok("junction", names.find((n) => n[0] === active)?.[1] ?? ""),
    ok("system-path"),
    { check: "conflicts", state: "warning", findings: conflicts() },
    userPathOk
      ? ok("user-path")
      : {
          check: "user-path",
          state: "error",
          findings: [
            {
              code: "user-path-missing-current",
              check: "user-path",
              severity: "error",
              message: `user PATH does not have ${root}\\bin\\php\\current`,
              subject: `${root}\\bin\\php\\current`,
              fixes: ["add-current-to-user-path", "integrate"],
            },
          ],
        },
    ok("composer-home", `${root}\\data\\composer`),
    ok("composer", "2.11.0"),
    ok("git", "2.56.1.2"),
    {
      check: "sqlite",
      state: "ok",
      detail: "3.55.0",
      findings: [
        {
          code: "sqlite-system-shadowed",
          check: "sqlite",
          severity: "info",
          message: "the system PATH has another sqlite3.exe",
          subject: "C:\Android\Sdk\platform-tools",
        },
      ],
    },
    ok("vc-runtime", "14.51.36247"),
    {
      check: "profile",
      state: "warning",
      detail: "6",
      findings: [
        {
          code: "profile-deviation",
          check: "profile",
          severity: "warning",
          message: `${n83}: extension intl is not enabled`,
          subject: n83,
          deviation: { kind: "missing-extension", name: "intl" },
        },
        {
          code: "profile-deviation",
          check: "profile",
          severity: "warning",
          message: `${n83}: memory_limit = 128M (profile: 2048M)`,
          subject: n83,
          deviation: { kind: "value-differs", key: "memory_limit", expected: "2048M", found: "128M" },
        },
        {
          code: "ini-extra-extension",
          check: "profile",
          severity: "info",
          message: `${n83}: extension sockets is enabled but not in the profile`,
          subject: n83,
          deviation: { kind: "extra-extension", name: "sockets" },
        },
      ],
    },
  ];
}

const pathKey = { hive: "HKCU" as const, subkey: "Environment" };
const userPath = { kind: "REG_SZ" as const, raw: `${root}\\bin\\wb;C:\\Users\\x\\bin` };

function plan(fix: string): FixPlan {
  if (fix === "repair-root")
    return {
      fix: "repair-root",
      noop: false,
      backup_dir: `${root}\\data\\backup`,
      plan: {
        from: "C:\\workbench",
        to: "D:\\dev\\workbench",
        links: [{ link: "D:\\dev\\workbench\\bin\\php\\current", from: "", to: "D:\\dev\\workbench\\bin\\php\\php-8.4.16-nts-Win32-vs17-x64" }],
        files: [{ path: "D:\\dev\\workbench\\etc\\mysql\\my.ini", hunks: [] }],
        pips: [],
        vars: [{ name: "Path", before: { raw: "C:\\workbench\\bin\\wb" }, after: { raw: "D:\\dev\\workbench\\bin\\wb" } }],
        run: null,
        pep514Tags: ["3.13"],
        profile: null,
        followups: [{ code: "uv-tool", subject: "ruff" }, { code: "venvs", subject: "" }],
        record: true,
        running: [],
      },
    };
  if (fix === "repair-git")
    return {
      fix: "repair-git",
      noop: false,
      backup_dir: `${root}\\data\\backup`,
      path: `${root}\\etc\\git\\gitconfig`,
      include_in: `${root}\\bin\\git\\git-2.56.1.2-win-x64`,
      hunks: [
        {
          old_start: 1,
          new_start: 1,
          lines: [
            { kind: "added", text: "[core]" },
            { kind: "added", text: "\tautocrlf = true" },
            { kind: "added", text: "[init]" },
            { kind: "added", text: "\tdefaultBranch = master" },
            { kind: "added", text: "[http]" },
            { kind: "added", text: "\tsslBackend = schannel" },
          ],
        },
      ],
    };
  if (fix === "migrate-composer")
    return {
      fix: "migrate-composer",
      noop: false,
      backup_dir: `${root}\\data\\backup`,
      plan: {
        phar: `${root}\\bin\\composer\\composer.phar`,
        version: "2.11.0",
        sha256: "1f0c4b1d1c6b9e2f5d7a8b3c4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f6071",
        dest: `${root}\\bin\\composer\\composer-2.11.0`,
        launchers: [`${root}\\bin\\composer\\composer.bat`, `${root}\\bin\\composer\\composer`],
        backup: `${root}\\data\\backup\\20261208-101500-composer`,
      },
    };
  if (fix === "integrate")
    return {
      fix: "integrate",
      noop: false,
      backup_dir: `${root}\\data\\backup`,
      composer_home: `${root}\\data\\composer`,
      current_link: `${root}\\bin\\php\\current`,
      plan: {
        path_exists: true,
        path: {
          key: pathKey,
          current: userPath,
          new: { ...userPath, raw: `${root}\\bin\\php\\current;${userPath.raw}` },
          added: [`${root}\\bin\\php\\current`],
          replaced: [],
        },
        composer_home: { state: "ours", value: { kind: "REG_SZ", raw: `${root}\\data\\composer` } },
        composer: true,
        junction: { state: "present", target: `${root}\\bin\\php\\${active}` },
        vars: [
          { name: "PNPM_HOME", ours: `${root}\\data\\pnpm`, state: "other", value: { kind: "REG_SZ", raw: "C:\\Users\\x\\AppData\\Local\\pnpm" } },
          { name: "pnpm_config_cache_dir", ours: `${root}\\data\\pnpm-cache`, state: "missing" },
        ],
        node_junction: { state: "present", target: `${root}\\bin\\node\\node-v24.22.3-win-x64` },
        pnpm_junction: { state: "no-builds" },
        mysql_junction: { state: "no-builds" },
        mailpit_junction: { state: "no-builds" },
        nginx_junction: { state: "no-builds" },
        postgres_junction: { state: "no-builds" },
        yarn_junction: { state: "no-builds" },
        yarn_launchers: false,
        bun_junction: { state: "no-builds" },
        deno_junction: { state: "no-builds" },
        python_junction: { state: "no-builds" },
        uv_junction: { state: "no-builds" },
        composer_junction: { state: "no-builds" },
        git_junction: { state: "no-builds" },
        java_junction: { state: "no-builds" },
        sqlite_junction: { state: "no-builds" },
        system_path: [{ kind: "node", entry: `${root}\\nvm` }],
      },
    };
  return {
    fix: "add-current-to-user-path",
    noop: false,
    backup_dir: `${root}\\data\\backup`,
    plan: {
      key: pathKey,
      current: userPath,
      new: { ...userPath, raw: `${root}\\bin\\php\\current;${userPath.raw}` },
      added: [`${root}\\bin\\php\\current`],
      replaced: [],
    },
  };
}

export async function doctorMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_conflicts":
      return conflicts();
    case "doctor":
      return emptyRoot ? doctor().map((c) => ({ ...c, state: "ok" as const, detail: undefined, findings: [] })) : doctor();
    case "plan_fix":
      return plan(String(args?.fix));
    case "plan_admin":
      return { ok: true, output: "== simulation (nothing is written)\n  [-] C:\\php" };
    case "apply_admin":
      return { ok: true, output: "== APPLY\n  [v] Done." };
    case "apply_fix":
      setUserPathOk(true);
      return { backup: `${root}\\data\\backup\\20261116-101500-path` };
    default:
      return UNHANDLED;
  }
}
