// The steps of the queue (downloads, installs, the Cleanup, new and deleted
// projects): the progress line and how far each one is.
import type { Job, Stage, Tool } from "./api";
import type { DeleteStep, NewStep } from "../features/projects/api";
import { formatSize } from "./format";
import { getT, type TextKey } from "./i18n";
import type { Item } from "../features/setup/api";

const CHECKING: Record<Exclude<Tool, "php">, TextKey> = {
  node: "common.stages.checking.node",
  pnpm: "common.stages.checking.pnpm",
  mysql: "common.stages.checking.mysql",
  mailpit: "common.stages.checking.mailpit",
  nginx: "common.stages.checking.nginx",
  postgresql: "common.stages.checking.postgresql",
  cloudflared: "common.stages.checking.cloudflared",
  composer: "common.stages.checking.composer",
  git: "common.stages.checking.git",
  python: "common.stages.checking.python",
  uv: "common.stages.checking.uv",
  yarn: "common.stages.checking.yarn",
  bun: "common.stages.checking.bun",
  deno: "common.stages.checking.deno",
  java: "common.stages.checking.java",
  sqlite: "common.stages.checking.sqlite",
};

/** Step of a download/install, for the progress line. */
export function stageText(s: Stage | null, tool: Job["tool"] = "php"): string {
  const t = getT();
  if (s && tool !== "php" && tool !== "cleanup" && tool !== "project") {
    switch (s.stage) {
      case "resolving":
        if (tool === "mysql") return t("common.stages.resolvingMysql");
        break;
      case "verifying":
        if (tool === "mysql") return t("common.stages.verifyingMysql", { file: s.file });
        break;
      case "checking":
        // A managed CLI (phase 25) is not a tool.
        return t((CHECKING as Partial<Record<string, TextKey>>)[tool] ?? "common.stages.checking.cli");
      case "extracting":
        if (tool === "python")
          return s.total
            ? t("common.stages.extractingBytes", { done: formatSize(s.done), total: formatSize(s.total) })
            : t("common.stages.extractingNoTotal");
        break;
      case "configuring":
        if (tool === "python") return t("common.stages.configuringPython");
        if (tool !== "node") return t("common.stages.configuringTool");
        return t("common.stages.configuringNode");
      case "validating":
        if (tool === "python") return t("common.stages.validatingPython");
        if (tool !== "node") return t("common.stages.validatingTool");
        return t("common.stages.validatingNode");
      case "moving":
        return t("common.stages.movingTool", { tool });
      default:
        break;
    }
  }
  if (!s) return t("common.stages.queued");
  switch (s.stage) {
    case "resolving":
      return t("common.stages.resolving");
    case "downloading":
      return s.total
        ? t("common.stages.downloading", { done: formatSize(s.done), total: formatSize(s.total) })
        : t("common.stages.downloadingNoTotal", { done: formatSize(s.done) });
    case "verifying":
      return t("common.stages.verifying", { file: s.file });
    case "extracting":
      return s.total
        ? t("common.stages.extracting", { done: s.done, total: s.total })
        : t("common.stages.extractingNoTotal");
    case "checking":
      return t("common.stages.checking.php");
    case "configuring":
      return t("common.stages.configuring");
    case "validating":
      return t("common.stages.validating");
    case "moving":
      return t("common.stages.moving");
    case "scanning":
      return s.total
        ? t("common.stages.scanning", { done: s.done, total: s.total, what: s.what })
        : t("common.stages.scanningNoTotal");
    case "cleaning":
      return t("common.stages.cleaning", { n: s.done + 1, total: s.total, what: s.what });
    case "transferring":
      return s.total
        ? t("common.stages.transferring", { what: s.what, done: formatSize(s.done), total: formatSize(s.total) })
        : s.done
          ? t("common.stages.transferringDone", { what: s.what, done: formatSize(s.done) })
          : s.what;
    case "step": {
      // The line of a setup step is the item: its name, not its key.
      const line = s.key.startsWith("setup-") && s.line ? t(`setup.items.${s.line as Item}`) : s.line;
      return line
        ? t("common.stages.stepLine", { n: s.done + 1, total: s.total, step: newStepText(s.key), line })
        : t("common.stages.step", { n: s.done + 1, total: s.total, step: newStepText(s.key) });
    }
    case "done":
      return t("common.stages.done");
  }
}

/** The steps of "Começar do zero" (phase 23). */
export type SetupStep =
  | "setup-prepare"
  | "setup-admin"
  | "setup-install"
  | "setup-integrate"
  | "setup-autostart"
  | "setup-https"
  | "setup-database"
  | "setup-services"
  | "setup-root-password";

const STEP: Record<NewStep | DeleteStep | SetupStep, TextKey> = {
  "setup-prepare": "setup.steps.prepare",
  "setup-admin": "setup.steps.admin",
  "setup-install": "setup.steps.install",
  "setup-integrate": "setup.steps.integrate",
  "setup-autostart": "setup.steps.autostart",
  "setup-https": "setup.steps.https",
  "setup-database": "setup.steps.database",
  "setup-services": "setup.steps.services",
  "setup-root-password": "setup.steps.rootPassword",
  create: "common.steps.create",
  download: "common.steps.download",
  discover: "common.steps.discover",
  database: "common.steps.database",
  env: "common.steps.env",
  key: "common.steps.key",
  migrate: "common.steps.migrate",
  front: "common.steps.front",
  move: "common.steps.move",
  site: "common.steps.site",
  verify: "common.steps.verify",
  // Excluir projeto (02/12/2026).
  unshare: "common.steps.unshare",
  "drop-database": "common.steps.dropDatabase",
  deps: "common.steps.deps",
  "trash-folder": "common.steps.trashFolder",
  unsite: "common.steps.unsite",
  "trash-files": "common.steps.trashFiles",
};

/** The steps of "Novo projeto" (phase 13) and of "Excluir projeto". */
export function newStepText(k: NewStep | DeleteStep | SetupStep): string {
  return getT()(STEP[k]);
}

/** How far a job is, 0 to 100, from its stage; `null` when it cannot be
 * told (no total known): the bar then slides instead.
 * - Installs and updates go through fixed bands: the download 3-70 %, the
 *   extraction 72-90 % by its files, then the checks, the configuration
 *   and the move.
 * - A new project counts its steps; the Cleanup and the databases count
 *   their items or bytes. */
export function stagePercent(s: Stage | null): number | null {
  if (!s) return 0;
  const frac = (done: number, total: number | null) => (total ? Math.min(1, done / total) : null);
  const band = (from: number, to: number, f: number | null) =>
    f === null ? null : Math.round(from + (to - from) * f);
  switch (s.stage) {
    case "resolving":
      return 2;
    case "downloading":
      return band(3, 70, frac(s.done, s.total));
    case "verifying":
      return 71;
    case "extracting":
      return s.total ? band(72, 90, frac(s.done, s.total)) : 72;
    case "checking":
      return 92;
    case "configuring":
      return 95;
    case "validating":
      return 96;
    case "moving":
      return 98;
    case "scanning":
    case "cleaning":
    case "transferring":
      return s.total ? Math.round(Math.min(1, s.done / s.total) * 100) : null;
    case "step":
      // The start of its band (src/lib/progress.ts moves it inside the band).
      return s.from;
    case "done":
      return 100;
  }
}
