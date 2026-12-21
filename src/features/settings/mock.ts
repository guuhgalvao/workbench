// Sample data for `npm run dev`: the Ajustes screen: autostart and the app
// info. Loaded by lib/mock.ts, only in a plain browser.
import { version as appVersion } from "../../../package.json";
import { featuresOff, root, UNHANDLED } from "../../lib/mock";
import type { Autostart } from "./api";
import { FEATURES, type FeatureView } from "../../lib/features";

let autostart: Autostart = {
  state: "off",
  exe: `${root}\\Workbench.exe`,
  key: "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
};

let hookInstalled = false;
const profile = "C:\\Users\\x\\Documents\\WindowsPowerShell\\Microsoft.PowerShell_profile.ps1";
const hookScript = `${root}\\etc\\shell\\hook.ps1`;

// Phase 25: what is off comes from `?off=` (lib/mock.ts); MySQL running and
// the Web with sites.
const features = (): FeatureView[] =>
  FEATURES.map((area) => ({
    area,
    on: !featuresOff.has(area),
    installed: area !== "share",
    blockers:
      area === "mysql"
        ? [{ kind: "running", service: "mysql" }]
        : area === "web" || area === "php"
          ? [{ kind: "sites", count: 3 }]
          : [],
  }));

export async function settingsMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_features":
      return features();
    case "set_feature":
      if (args?.on) featuresOff.delete(args.area as string);
      else featuresOff.add(args?.area as string);
      return features();
    case "get_root":
      return { root, integrated: root, status: { state: "same" } };
    case "get_autostart":
      return autostart;
    case "set_autostart":
      autostart = { ...autostart, state: args?.on ? "on" : "off" };
      return autostart;
    case "get_app_info":
      return { version: appVersion, root, test: false, last_open_ms: 312, language: "pt-BR", system_language: "pt-BR" };
    case "get_shell_hook":
      return {
        script: hookScript,
        scriptState: hookInstalled ? "current" : "missing",
        hosts: [
          {
            host: "powershell",
            name: "Windows PowerShell",
            found: true,
            profile,
            exists: hookInstalled,
            installed: hookInstalled,
            current: hookInstalled,
            policy: "RemoteSigned",
            blocked: false,
            promptAfter: false,
          },
        ],
      };
    case "plan_shell_hook": {
      const kind = args?.action === "remove" ? "removed" : "added";
      const lines = [
        "# BEGIN Workbench shell hook (wb shell hook remove)",
        `if (Test-Path -LiteralPath '${hookScript}') { . '${hookScript}' }`,
        "# END Workbench shell hook",
      ];
      return {
        profiles: [
          {
            host: "powershell",
            name: "Windows PowerShell",
            path: profile,
            changed: true,
            hunks: [{ old_start: 1, new_start: 1, lines: lines.map((text) => ({ kind, text })) }],
          },
        ],
        writesScript: args?.action === "install",
        script: hookScript,
        changed: true,
        check: "mock",
      };
    }
    case "apply_shell_hook":
      hookInstalled = args?.action === "install";
      return null;
    default:
      return UNHANDLED;
  }
}
