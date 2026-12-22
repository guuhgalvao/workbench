// Sample data for `npm run dev`: the screen "CLIs" (phase 25). Loaded by
// lib/mock.ts, only in a plain browser. `?clis=none` shows a PC without any.
import { root, UNHANDLED, wait } from "../../lib/mock";
import type { AccountView, CliCatalog, CliLatest, CliView } from "./api";

const none = new URLSearchParams(location.search).get("clis") === "none";
const user = "C:\\Users\\dev";

function clis(): CliView[] {
  const base = { managed: false, installed: null, pathEntry: null, pathOk: false, account: false, accountNetwork: false, latest: false };
  if (none) {
    return [
      { ...base, id: "aws", label: "AWS CLI", link: "https://aws.amazon.com/cli/", found: [] },
      { ...base, id: "docker", label: "Docker CLI", link: "https://docs.docker.com/", found: [] },
    ];
  }
  return [
    {
      ...base,
      id: "gh",
      label: "GitHub CLI",
      link: "https://cli.github.com/",
      managed: true,
      installed: { version: "2.80.1", name: "gh-2.80.1-win-x64", dir: `${root}\\bin\\gh\\gh-2.80.1-win-x64`, active: true },
      pathEntry: `${root}\\bin\\gh\\current\\bin`,
      pathOk: true,
      account: true,
      found: [
        { id: "gh", path: `${root}\\bin\\gh\\current\\bin\\gh.exe`, origin: "workbench", version: "2.80.1", onPath: true, first: true },
        { id: "gh", path: "C:\\Program Files\\GitHub CLI\\gh.exe", origin: "system", version: "2.74.0", onPath: true, first: false },
      ],
    },
    {
      ...base,
      id: "kubectl",
      label: "kubectl",
      link: "https://kubernetes.io/docs/tasks/tools/",
      managed: true,
      pathEntry: `${root}\\bin\\kubectl\\current`,
      found: [
        {
          id: "kubectl",
          path: "C:\\Program Files\\Docker\\Docker\\resources\\bin\\kubectl.exe",
          origin: "system",
          version: null,
          onPath: true,
          first: true,
        },
      ],
    },
    {
      ...base,
      id: "aws",
      latest: true,
      label: "AWS CLI",
      link: "https://aws.amazon.com/cli/",
      account: true,
      accountNetwork: true,
      found: [{ id: "aws", path: "C:\\Program Files\\Amazon\\AWSCLIV2\\aws.exe", origin: "system", version: "2.31.0", onPath: true, first: true }],
    },
    {
      ...base,
      id: "gcloud",
      latest: true,
      label: "Google Cloud CLI",
      link: "https://cloud.google.com/sdk/docs/install",
      account: true,
      found: [
        {
          id: "gcloud",
          path: `${user}\\AppData\\Local\\Google\\Cloud SDK\\google-cloud-sdk\\bin\\gcloud.cmd`,
          origin: "user",
          version: "590.0.1",
          onPath: true,
          first: true,
        },
      ],
    },
    {
      ...base,
      id: "eas",
      latest: true,
      label: "EAS CLI",
      link: "https://docs.expo.dev/eas/",
      account: true,
      accountNetwork: true,
      found: [
        { id: "eas", path: `${root}\\data\\pnpm\\bin\\eas.cmd`, origin: "npm", version: "28.5.0", onPath: true, first: true },
        { id: "eas", path: `${root}\\bin\\node\\node-v22.20.0-win-x64\\eas.cmd`, origin: "npm", version: "27.1.0", onPath: false, first: false },
      ],
    },
    {
      ...base,
      id: "docker",
      label: "Docker CLI",
      link: "https://docs.docker.com/desktop/setup/install/windows-install/",
      found: [
        {
          id: "docker",
          path: "C:\\Program Files\\Docker\\Docker\\resources\\bin\\docker.exe",
          origin: "system",
          version: "29.1.2",
          onPath: true,
          first: true,
        },
      ],
    },
    { ...base, id: "vercel", label: "Vercel CLI", link: "https://vercel.com/docs/cli", latest: true, found: [] },
  ];
}

export async function clisMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_clis":
      await wait(250);
      return clis();
    case "get_cli_account": {
      await wait(400);
      const id = String(args?.id);
      const view: AccountView =
        id === "gh"
          ? { id, state: "signed-in", identity: "dev (keyring)" }
          : id === "gcloud"
            ? { id, state: "signed-in", identity: "dev@example.com" }
            : args?.network
              ? { id, state: "signed-out", identity: null }
              : { id, state: "not-asked", identity: null };
      return view;
    }
    case "get_cli_catalog": {
      await wait(150);
      const id = String(args?.id);
      const versions = id === "gh" ? ["2.81.0", "2.80.1"] : ["1.35.0", "1.34.3", "1.33.7"];
      const c: CliCatalog = {
        id,
        releases: versions.map((version) => ({ version, file: "", url: "", date: "2026-12-04" })),
        fetchedAt: "2026-12-21T09:00:00",
        refreshError: null,
      };
      return c;
    }
    case "get_cli_latest": {
      const id = String(args?.id);
      const known: Record<string, string> = { aws: "2.44.6", gcloud: "596.0.1" };
      const fresh: Record<string, string> = args?.refresh ? { eas: "28.5.0" } : {};
      const version = { ...known, ...fresh }[id] ?? null;
      if (args?.refresh) await wait(500);
      const v: CliLatest = { id, version, fetchedAt: version ? "2026-12-21T09:00:00" : null, refreshError: null };
      return v;
    }
    case "get_docker":
      await wait(300);
      return {
        context: "desktop-linux",
        endpoint: { kind: "local", pipe: "\\\\.\\pipe\\dockerDesktopLinuxEngine" },
        engine: { state: "running", version: "29.1.2" },
        compose: "2.40.3",
      };
    case "plan_cli_remove":
      return {
        id: args?.id,
        installed: { version: "2.80.1", name: "gh-2.80.1-win-x64", dir: `${root}\\bin\\gh\\gh-2.80.1-win-x64`, active: true },
        link: `${root}\\bin\\gh\\current`,
        packages: [],
      };
    case "plan_cli_unpath": {
      // The gh of the MSI is in the system PATH; any other copy is refused
      // as a shared folder (the kubectl of Docker Desktop).
      const path = String(args?.path ?? "");
      const folder = path.replace(/\\[^\\]+$/, "");
      const user = { current: { raw: "" }, new: { raw: "" }, removed: [] };
      return path.includes("GitHub CLI")
        ? { id: args?.id, copy: path, folder, user, system: [`${folder}\\`], others: [], refusal: null }
        : { id: args?.id, copy: path, folder, user, system: [], others: ["docker.exe", "docker-compose.exe"], refusal: "shared" };
    }
    case "install_cli":
    case "update_cli":
    case "apply_cli_unpath":
    case "open_apps_settings":
    case "apply_cli_remove":
    case "open_cli_link":
    case "open_cli_folder":
      return null;
    default:
      return UNHANDLED;
  }
}
