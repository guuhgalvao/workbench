// Sample data for `npm run dev`: the Projetos and Novo projeto screens and the
// project deletion (phase 13). Loaded by lib/mock.ts, only in a plain browser.
import type { Job } from "../../lib/api";
import { jobs, mockSites, root, setJobs, UNHANDLED, wait, emptyRoot } from "../../lib/mock";
import type {
  DeleteOptions,
  DeletePlan,
  DeleteStep,
  NewPlan,
  NewRequest,
  NewStep,
  Project,
  Runtime,
  VersionEntry,
} from "./api";
import { mockShares } from "../web/mock";

const isAppKind = (k: string) => k === "next" || k === "expo" || k === "vite";

function newSteps(r: NewRequest): NewStep[] {
  return isAppKind(r.kind)
    ? ["create", "move"]
    : r.kind === "laravel"
      ? ["create", "discover", "database", "env", "key", "migrate", ...(r.kit ? (["front"] as NewStep[]) : []), "move", "site", "verify"]
      : r.kind === "wordpress"
        ? ["download", "database", "move", "site", "verify"]
        : ["create", ...(r.db ? (["database"] as NewStep[]) : []), "move", "site", "verify"];
}

// The weights of `newproject::Step::weight` (the bands of the bar).
const SITE_WEIGHT: Partial<Record<NewStep, number>> = {
  create: 50, download: 30, front: 25, migrate: 8, database: 6, site: 6, discover: 4, move: 3, verify: 3,
};

/** The projects made in browser mode. */
let createdProjects: Project[] = [];

function emitJobs() {
  window.dispatchEvent(new CustomEvent("mock:jobs-changed", { detail: jobs }));
}

/** A new project in browser mode: its steps run on timers (8 s to create). */
function runNewProject(r: NewRequest): Job {
  const app = isAppKind(r.kind);
  const steps = newSteps(r);
  const w = steps.map((s) => (app ? (s === "create" ? 85 : 15) : (SITE_WEIGHT[s] ?? 2)));
  const sum = w.reduce((a, b) => a + b, 0);
  const id = jobs.length + 1;
  const folder = `${root}\\${app ? "apps" : "www"}\\${r.name}`;
  const update = (patch: Partial<Job>) => {
    setJobs(jobs.map((j) => (j.id === id ? ({ ...j, ...patch } as Job) : j)));
    emitJobs();
  };
  setJobs([
    ...jobs,
    { id, kind: "new-project", tool: "project", name: r.kind, version: r.name, from: null, status: "running", stage: null, outcome: null },
  ]);
  let i = 0;
  let acc = 0;
  const next = () => {
    if (i >= steps.length) {
      createdProjects = [
        ...createdProjects,
        {
          ...mockProjects()[mockSites.length],
          name: r.name,
          folder,
          location: app ? "apps" : "www",
          kind: r.kind === "vite" ? "vite-react" : r.kind,
          site: app ? null : { name: r.name, url: `https://${r.name}.test/`, php: "8.4.28" },
          git: null,
          issues: [],
          versions: [],
        },
      ];
      update({ status: "done", stage: null, outcome: {
          downloaded: false,
          not_applied: [],
          final_problem: null,
          switched: false,
          missing_dlls: [],
          old_removed: false,
          db_messages: [],
          new_folder: folder,
          new_url: app ? null : `https://${r.name}.test/`,
        } as unknown as Job["outcome"],
      });
      return;
    }
    const from = Math.round((acc / sum) * 100);
    acc += w[i];
    const to = Math.round((acc / sum) * 100);
    const key = steps[i];
    const long = key === "create" || key === "download" || key === "front";
    let lines = 0;
    const tick = setInterval(() => {
      lines += 3;
      update({ stage: { stage: "step", what: key, key, done: i, total: steps.length, line: `linha ${lines}`, from, to, lines } });
    }, 400);
    update({ stage: { stage: "step", what: key, key, done: i, total: steps.length, line: null, from, to, lines } });
    setTimeout(() => {
      clearInterval(tick);
      i += 1;
      next();
    }, long ? 8000 : 1200);
  };
  setTimeout(next, 100);
  return jobs[jobs.length - 1];
}

/** Excluir projeto in browser mode (02/12/2026): what it would take. */
let deletedFolders: string[] = [];

function deletePlan(dir: string): DeletePlan {
  const p = mockProjects().find((x) => x.folder === dir)!;
  const site = p.site?.name ?? null;
  const own = p.database?.startsWith("MySQL ") && p.location === "www" && !p.name.startsWith("health");
  return {
    name: p.name,
    folder: p.folder,
    location: p.location,
    kind: p.kind,
    bytes: 48 * 1024 * 1024,
    deps: p.kind === "laravel" ? [`${p.folder}\\node_modules`, `${p.folder}\\vendor`] : [`${p.folder}\\node_modules`],
    depsBytes: 612 * 1024 * 1024,
    site,
    siteEntry: !!site,
    siteFiles: site ? [`${root}\\etc\\ssl\\sites\\${site}.crt`, `${root}\\etc\\ssl\\sites\\${site}.key`] : [],
    logs: [`${root}\\data\\logs\\new-${p.name}.log`],
    shared: mockShares.some((x) => x.site === site),
    database: own
      ? {
          engine: "mysql",
          name: p.database!.slice(6),
          user: p.name.startsWith("arm") ? `${p.name.replace(/-/g, "_")}_user` : null,
          userSharedWith: null,
          exists: true,
        }
      : null,
    databaseKept: p.database && !own
      ? p.location === "apps"
        ? { label: p.database, reason: "app", detail: "" }
        : { label: p.database, reason: "other-port", detail: "3307|3306" }
      : null,
    problems: [],
  };
}

function runDelete(dir: string, opts: DeleteOptions): Job {
  const plan = deletePlan(dir);
  const steps: [DeleteStep, number][] = [
    ...(plan.shared ? ([["unshare", 5]] as [DeleteStep, number][]) : []),
    ...(plan.database && opts.database ? ([["drop-database", 30]] as [DeleteStep, number][]) : []),
    ["deps", 25],
    ["trash-folder", 25],
    ...(plan.site ? ([["unsite", 10]] as [DeleteStep, number][]) : []),
    ["trash-files", 5],
  ];
  const sum = steps.reduce((a, [, w]) => a + w, 0);
  const id = jobs.length + 1;
  const update = (patch: Partial<Job>) => {
    setJobs(jobs.map((j) => (j.id === id ? ({ ...j, ...patch } as Job) : j)));
    emitJobs();
  };
  setJobs([
    ...jobs,
    { id, kind: "project-delete", tool: "project", name: `project-delete-${plan.name}`, version: plan.name, from: null, status: "running", stage: null, outcome: null },
  ]);
  let i = 0;
  let acc = 0;
  const next = () => {
    if (i >= steps.length) {
      deletedFolders = [...deletedFolders, dir];
      update({
        status: "done",
        stage: null,
        outcome: {
          downloaded: false,
          not_applied: [],
          final_problem: null,
          switched: false,
          missing_dlls: [],
          old_removed: false,
          db_file: plan.database && opts.backup ? `${root}\\data\\backup\\mysql\\20261202-101500` : null,
          db_messages: plan.database && opts.database ? [`MySQL ${plan.database.name} excluído`] : [],
          new_folder: dir,
        } as unknown as Job["outcome"],
      });
      return;
    }
    const [key, w] = steps[i];
    const from = Math.round((acc / sum) * 100);
    acc += w;
    const to = Math.round((acc / sum) * 100);
    update({ stage: { stage: "step", what: key, key, done: i, total: steps.length, line: null, from, to, lines: 0 } });
    setTimeout(() => {
      i += 1;
      next();
    }, 1200);
  };
  setTimeout(next, 100);
  return jobs[jobs.length - 1];
}

function asks(
  runtime: Runtime,
  raw: string,
  source: string,
  file: string,
  version: string | null,
): VersionEntry {
  const dir = version ? `${root}\\bin\\${runtime}\\${runtime}-${version}-win-x64` : null;
  return { runtime, raw, file, source, understood: true, version, dir };
}

/** The screen "Projetos" (02/12/2026): the sites of the mock and some apps. */
function mockProjects(): Project[] {
  if (emptyRoot) return [];
  const sites: Project[] = mockSites.map((s, i) => ({
    name: s.name,
    folder: s.folder,
    location: "www",
    kind: s.name.startsWith("portfolio") ? "wordpress" : "laravel",
    version: s.name.startsWith("portfolio") ? "7.1.5" : ["13.38.0", "12.40.1", "11.48.0"][i % 3],
    site: { name: s.name, url: `https://${s.name}.test/`, php: "8.4.28" },
    node: null,
    python: null,
    java: null,
    packageManager: "composer",
    scripts: ["dev", "test"],
    devCommand: "composer run dev",
    database: s.name.startsWith("portfolio") ? null : `MySQL ${s.name.replace(/-/g, "_")}`,
    git: { branch: i % 2 ? "main" : "feat/novidade", changed: i % 4 },
    compose: i === 1 ? "compose.yaml" : null,
    modified: 1_764_600_000 - i * 86_400,
    issues: i % 4 ? [{ code: "git-changes" as const, detail: `${i % 4}|${i % 2 ? "main" : "feat/novidade"}` }] : [],
    versions: [],
  }));
  const apps: Project[] = [
    ["notes-api", "next", "16.4.3", "pnpm", "pnpm dev"],
    ["recipes-app", "expo", "~58.0.16", "pnpm", "pnpm start"],
    ["store_vue", "vite-vue", "^7.0.0", "yarn", "yarn dev"],
  ].map(([name, kind, version, pm, dev], i) => ({
    name,
    folder: `${root}\\apps\\${name}`,
    location: "apps" as const,
    kind,
    version,
    site: null,
    node: {
      wants: i === 2 ? "16" : ">=22",
      file: i === 2 ? ".nvmrc" : "package.json",
      installed: i === 2 ? null : "26.13.1",
      installedName: null,
      understood: true,
    },
    python: null,
    java:
      kind === "expo"
        ? {
            wants: "17+",
            file: "package.json",
            source: "react-native" as const,
            unknown: null,
            gradle: "9.4.1",
            installed: "21.0.13.1",
            installedName: "jdk-21.0.13.1-win-x64",
          }
        : null,
    packageManager: pm,
    scripts: ["dev", "build", "lint"],
    devCommand: dev,
    database: null,
    git: { branch: "main", changed: i },
    compose: i === 0 ? "docker-compose.yml" : null,
    modified: 1_764_600_000 - i * 3_600,
    versions:
      i === 0
        ? [asks("bun", "1.4", "workbench", `${root}\\apps\\${name}\\.workbench.json`, "1.4.5")]
        : i === 2
          ? [asks("php", "8.2", "php-version", `${root}\\apps\\${name}\\.php-version`, null)]
          : [],
    issues: [
      ...(i === 2 ? [{ code: "php-missing" as const, detail: "8.2|.php-version" }] : []),
      ...(i === 2 ? [{ code: "node-missing" as const, detail: "16|.nvmrc" }] : []),
      ...(i === 2 ? [{ code: "lockfiles-multiple" as const, detail: "yarn.lock, package-lock.json" }] : []),
      ...(i === 2 ? [{ code: "yarn-version-missing" as const, detail: "1.21.1" }] : []),
      ...(i ? [{ code: "git-changes" as const, detail: `${i}|main` }] : []),
    ],
  }));
  const media: Project = {
    name: "media-studio",
    folder: `${root}\\apps\\media-studio`,
    location: "apps",
    kind: "python",
    version: null,
    site: null,
    node: null,
    java: null,
    python: {
      wants: "3.12",
      file: ".python-version",
      installed: "3.12.16",
      installedName: "python-3.12.16-win-x64",
      understood: true,
      venvs: [
        {
          dir: `${root}\\apps\\media-studio\\.venv`,
          home: "C:\\Users\\x\\AppData\\Roaming\\uv\\python\\cpython-3.12-windows-x86_64-none",
          version: "3.12.13",
          kind: "other",
        },
      ],
    },
    packageManager: "uv",
    scripts: [],
    devCommand: null,
    database: null,
    git: { branch: "main", changed: 0 },
    compose: null,
    modified: 1_764_500_000,
    issues: [],
    versions: [],
  };
  return [...sites, ...apps, media, ...createdProjects].filter((p) => !deletedFolders.includes(p.folder));
}

export async function projectsMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "open_project_terminal":
      return null;
    case "plan_project_pin": {
      const changes = (args?.changes ?? {}) as Record<string, string | null>;
      // As the core does: what the file has today stays, plus the changes.
      const project = mockProjects().find((p) => p.folder === args?.dir);
      const today = (project?.versions ?? []).filter((e) => e.source === "workbench");
      const before = Object.fromEntries(today.map((e) => [e.runtime, e.raw]));
      const text = (members: Record<string, string | null>) => {
        const kept = Object.entries(members).filter(([, v]) => v);
        return ["{", ...kept.map(([k, v], i) => `  "${k}": "${v}"${i + 1 < kept.length ? "," : ""}`), "}"];
      };
      const old = today.length ? text(before) : [];
      const next = text({ ...before, ...changes });
      await wait(80);
      return {
        file: `${String(args?.dir)}\\.workbench.json`,
        exists: today.length > 0,
        noop: false,
        diff: [
          {
            old_start: 1,
            new_start: 1,
            lines: [
              { kind: old.length ? "same" : "added", text: "{" },
              ...old.filter((l) => !next.includes(l)).map((l) => ({ kind: "removed", text: l })),
              ...next.slice(1).map((l) => ({ kind: old.includes(l) ? "same" : "added", text: l })),
            ],
          },
        ],
        after: `${next.join("\n")}\n`,
      };
    }
    case "apply_project_pin":
      await wait(120);
      return null;
    case "get_new_projects":
      return [];
    case "get_projects":
      await wait(200);
      return mockProjects();
    case "open_project_folder":
    case "open_project_code":
    case "plan_project_delete":
      await wait(300);
      return deletePlan(String(args?.dir));
    case "start_project_delete":
      await wait(150);
      return runDelete(String(args?.dir), args?.options as DeleteOptions);
    case "run_project_dev":
    case "set_project_node":
      return null;
    case "plan_new_project": {
      await wait(120);
      const r = args?.request as NewRequest;
      const app = r.kind === "next" || r.kind === "expo" || r.kind === "vite";
      const tpl = r.template ?? (r.kind === "vite" ? "react-ts" : r.kind === "expo" ? "default" : null);
      const creator = { next: "next-app", expo: "expo-app", vite: "vite" }[r.kind as "next" | "expo" | "vite"];
      const steps = newSteps(r);
      const plan: NewPlan = {
        request: r,
        folder: `${root}\\${app ? "apps" : "www"}\\${r.name}`,
        staging: `${root}\\tmp\\staging\\new-${r.name}`,
        url: app ? "" : `https://${r.name}.test/`,
        command: app
          ? `${r.pnpm ? "pnpm create" : "npm exec --yes -- create-"}${r.pnpm ? " " : ""}${creator} ${r.name}${tpl && r.kind !== "next" ? ` --template ${tpl}` : ""}`
          : null,
        template: app ? tpl : null,
        php: { version: "8.4.28", line: "8.4" },
        phpChoice: r.php ?? "active",
        package: r.kind === "laravel" ? (r.kit ? `laravel/${r.kit}-starter-kit` : "laravel/laravel") : null,
        node: r.kit ? `${root}\\bin\\node\\node-v24.22.3-win-x64` : null,
        nodeVersion: r.kit ? "24.22.3" : null,
        database: r.db ? r.name.replace(/-/g, "_") : null,
        env:
          r.kind === "laravel"
            ? [
                ["APP_NAME", r.name],
                ["APP_URL", `https://${r.name}.test`],
                ["MAIL_MAILER", "smtp"],
                ["MAIL_HOST", "127.0.0.1"],
                ["MAIL_PORT", "1025"],
              ]
            : [],
        steps,
        resume: false,
        done: [],
        problems: mockSites.some((s) => s.name === r.name) ? [`there is already a site ${r.name}`] : [],
      };
      return plan;
    }
    case "start_new_project":
      await wait(200);
      return runNewProject(args?.request as NewRequest);
    case "resume_new_project":
      await wait(200);
      throw new Error("No modo navegador, o Novo projeto só mostra o plano.");
    case "discard_new_project":
      return null;
    default:
      return UNHANDLED;
  }
}
