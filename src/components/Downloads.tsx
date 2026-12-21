// PHP page sections of phase 5: the download queue and the builds available
// for download, grouped by minor, each with its state on this PC.
import { useEffect, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  deletePackage,
  type DownloadedPackage,
  type Tool,
  cancelJob,
  type CatalogEntry,
  type CatalogView,
  dismissJob,
  getJobs,
  installVersion,
  type Job,
  onJobsChanged,
  retryJob,
} from "../lib/api";
import { buildLabel, notAppliedText } from "../features/php/text";
import { formatDate, formatDateTime, formatSize } from "../lib/format";
import { getT, type TextKey, useT } from "../lib/i18n";
import { stageText } from "../lib/stages";
import { useSmoothPercent } from "../lib/progress";
import { cn } from "../lib/utils";
import { FluentIcon, G } from "./FluentIcon";
import { Expander, ExpanderRow, InfoBar, SettingsCard, SettingsGroup } from "./Settings";
import { MoreMenu } from "./settings/MoreMenu";
import { StatusIcon } from "./StatusIcon";
import { Button } from "./ui/button";

/** The queue, kept current by `jobs-changed`. */
export function useJobs() {
  const qc = useQueryClient();
  const jobs = useQuery({ queryKey: ["jobs"], queryFn: getJobs });
  useEffect(() => {
    const off = onJobsChanged((list) => {
      const before = qc.getQueryData<Job[]>(["jobs"]) ?? [];
      qc.setQueryData(["jobs"], list);
      // A job ended: the builds and the catalog states changed.
      const ended = list.some(
        (j) =>
          (j.status === "done" || j.status === "failed") &&
          before.find((b) => b.id === j.id)?.status === "running",
      );
      if (ended) {
        qc.invalidateQueries({ queryKey: ["state"] });
        qc.invalidateQueries({ queryKey: ["catalog"] });
        qc.invalidateQueries({ queryKey: ["tool-catalog"] });
        qc.invalidateQueries({ queryKey: ["doctor"] });
        qc.invalidateQueries({ queryKey: ["profile-matrix"] });
      }
    });
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return jobs.data ?? [];
}

export function ProgressBar({ value }: { value: number | null }) {
  return (
    <div className="h-1 w-full overflow-hidden rounded-full bg-control-strong/30" role="progressbar"
      aria-valuenow={value ?? undefined} aria-valuemin={0} aria-valuemax={100}>
      <div
        className={cn(
          "h-full rounded-full bg-accent",
          // Known: the width follows it. Unknown: a band slides across.
          value === null ? "progress-indeterminate w-1/3" : "transition-[width] duration-500 ease-linear",
        )}
        style={value === null ? undefined : { width: `${Math.max(2, Math.min(100, value))}%` }}
      />
    </div>
  );
}

/** `PHP`, `Node`, `pnpm`, `MySQL`, `Mailpit`. */
export function toolLabel(tool: Job["tool"]): string {
  const labels: Record<string, string | undefined> = {
    php: "PHP",
    node: "Node",
    pnpm: "pnpm",
    mysql: "MySQL",
    mailpit: "Mailpit",
    nginx: "Nginx",
    postgresql: "PostgreSQL",
    cloudflared: "cloudflared",
    composer: "Composer",
    git: "Git",
    python: "Python",
    uv: "uv",
    yarn: "Yarn",
    bun: "Bun",
    deno: "Deno",
    java: "Java",
    sqlite: "SQLite",
    cleanup: getT()("versions.tools.cleanup"),
    project: getT()("versions.tools.project"),
  };
  // A managed CLI (phase 25) is named by its command (`gh`, `kubectl`).
  return labels[tool] ?? tool;
}

/** "PHP 8.3.36-1", "Node 24.22.3", "MySQL 8.4.13.1" from a folder name. */
export function folderLabel(tool: Job["tool"], name: string) {
  if (tool === "php") return buildLabel(name);
  const m = /^(?:node-v|pnpm-|mysql-|mailpit-|nginx-|python-|uv-|composer-|git-|yarn-|bun-|deno-|sqlite-|jdk-)(\d+\.\d+\.\d+(?:\.\d+)?)(?:-|$)/i.exec(name);
  if (m) return `${toolLabel(tool)} ${m[1]}`;
  // A managed CLI: `<id>-<version>-win-x64`.
  const cli = /^([a-z0-9]+)-(\d+\.\d+\.\d+)-win-x64$/i.exec(name);
  return cli && cli[1].toLowerCase() === tool ? `${toolLabel(tool)} ${cli[2]}` : name;
}

/** The jobs of the screen "Bancos". */
const DB_KIND: Partial<Record<Job["kind"], [TextKey, TextKey]>> = {
  "db-import": ["versions.jobs.db.dbImport", "versions.jobs.db.dbImportDone"],
  "db-export": ["versions.jobs.db.dbExport", "versions.jobs.db.dbExportDone"],
  "db-backup": ["versions.jobs.db.dbBackup", "versions.jobs.db.dbBackupDone"],
  "db-drop": ["versions.jobs.db.dbDrop", "versions.jobs.db.dbDropDone"],
  "db-empty": ["versions.jobs.db.dbEmpty", "versions.jobs.db.dbEmptyDone"],
};

function jobTitle(j: Job) {
  const t = getT();
  if (j.kind === "setup") return t("setup.job.title");
  if (j.kind === "import") return t("transfer.job.running");
  if (j.kind === "new-project") return t("versions.jobs.newProject", { name: j.version });
  if (j.kind === "project-delete") return t("versions.jobs.deleteProject", { name: j.version });
  const db = DB_KIND[j.kind];
  if (db) return `${t(db[0])} · ${toolLabel(j.tool)}${j.version ? ` · ${j.version}` : ""}`;
  return j.kind === "update" && j.from
    ? `${folderLabel(j.tool, j.from)} → ${toolLabel(j.tool)} ${j.version}`
    : `${toolLabel(j.tool)} ${j.version}`;
}

/** "Instalada…" line of a finished job. */
function updateDoneText(j: Job) {
  const t = getT();
  const o = j.outcome;
  if (j.kind === "setup") return t("setup.job.done");
  if (j.kind === "import") return o?.final_problem ?? t("transfer.job.done");
  if (j.kind === "project-delete")
    return o?.db_file ? t("versions.jobs.deletedBackup", { file: o.db_file }) : t("versions.jobs.deleted");
  if (j.kind === "new-project") {
    // An app (no address) is just its folder; the actions come below.
    if (!o?.new_url) return t("versions.jobs.ready", { target: o?.new_folder ?? j.version });
    return o.new_check
      ? t("versions.jobs.readyCheck", { url: o.new_url, check: o.new_check })
      : t("versions.jobs.readyNoNginx", { url: o.new_url });
  }
  const db = DB_KIND[j.kind];
  if (db) {
    const file = o?.db_file;
    const done = t(db[1]);
    if (!file) return done;
    if (j.kind === "db-drop" || j.kind === "db-empty") return t("versions.jobs.dbDoneBackup", { done, file });
    return t("versions.jobs.dbDoneFile", { done, file });
  }
  const ready = !o?.version_output
    ? t("versions.jobs.installed")
    : o.npm
      ? t("versions.jobs.installedOutputNpm", { output: o.version_output, npm: o.npm })
      : t("versions.jobs.installedOutput", { output: o.version_output });
  if (j.kind !== "update" || !o) return t("versions.jobs.readyToUse", { installed: ready });
  const active = o.switched ? t("versions.jobs.andActive", { installed: ready }) : ready;
  if (o.old_removed && j.from)
    return t("versions.jobs.oldTrashed", { done: active, folder: folderLabel(j.tool, j.from) });
  return t("versions.jobs.oldKept", { done: active, tool: j.tool });
}

export function JobCard({ j }: { j: Job }) {
  const t = useT();
  const qc = useQueryClient();
  const act = useMutation({
    mutationFn: (f: () => Promise<void>) => f(),
    onSettled: () => qc.invalidateQueries({ queryKey: ["jobs"] }),
  });
  const s = j.stage;
  const pct = useSmoothPercent(s, j.status === "running");
  let status: ReactNode;
  switch (j.status) {
    case "queued":
      status = t("common.stages.queued");
      break;
    case "running":
      status = stageText(s, j.tool);
      break;
    case "done":
      status = (
        <span className="flex items-center gap-1">
          <StatusIcon status="ok" size={12} />
          {updateDoneText(j)}
        </span>
      );
      break;
    case "failed":
      status = <span className="text-critical">{j.message}</span>;
      break;
    case "cancelled":
      status =
        j.kind === "new-project"
          ? t("versions.jobs.cancelledProject")
          : t("versions.jobs.cancelled", { tool: j.tool });
      break;
  }
  const notes = [
    ...(j.outcome?.not_applied.map(notAppliedText) ?? []),
    ...(j.outcome?.final_problem ? [j.outcome.final_problem] : []),
    ...(j.outcome?.missing_dlls.map((dll) => t("versions.jobs.missingDll", { dll })) ?? []),
    // A project deleted, or old SQLite files that stayed.
    ...(j.kind === "project-delete" || j.tool === "sqlite" ? (j.outcome?.db_messages ?? []) : []),
    ...(j.outcome?.remove_problem
      ? [t("versions.jobs.removeProblem", { tool: j.tool, problem: j.outcome.remove_problem })]
      : []),
  ];
  return (
    <div className="rounded-control border border-card-stroke bg-card px-4 py-3">
      <div className="flex items-center gap-4">
        <span className="flex w-5 shrink-0 justify-center">
          <FluentIcon glyph={G.download} size={20} />
        </span>
        <div className="min-w-0 flex-1">
          <div className="text-body">{jobTitle(j)}</div>
          <div className="text-caption text-fg-2">{status}</div>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {(j.status === "queued" || j.status === "running") && (
            <Button onClick={() => act.mutate(() => cancelJob(j.id))}>{t("common.actions.cancel")}</Button>
          )}
          {(j.status === "failed" || j.status === "cancelled") && (
            <Button onClick={() => act.mutate(() => retryJob(j.id))}>
              <FluentIcon glyph={G.refresh} />
              {t("versions.jobs.retry")}
            </Button>
          )}
          {(j.status === "done" || j.status === "failed" || j.status === "cancelled") && (
            <Button
              variant="subtle"
              size="icon"
              aria-label={t("versions.jobs.dismiss")}
              title={t("versions.jobs.dismiss")}
              onClick={() => act.mutate(() => dismissJob(j.id))}
            >
              <FluentIcon glyph={G.dismiss} size={12} />
            </Button>
          )}
        </div>
      </div>
      {(j.status === "running" || (j.status === "done" && j.kind === "new-project")) && (
        <div className="mt-3 ps-9">
          {/* A finished new project keeps its bar full (it ran to 100 %). */}
          <ProgressBar value={j.status === "done" ? 100 : pct} />
        </div>
      )}
      {notes.length > 0 && (
        <ul className="mt-2 flex flex-col gap-0.5 ps-9">
          {notes.map((n) => (
            <li key={n} className="flex items-center gap-2 text-caption text-caution">
              <StatusIcon status="warning" size={12} />
              {n}
            </li>
          ))}
        </ul>
      )}
      {act.isError && <div className="mt-2 ps-9 text-caption text-critical">{String(act.error)}</div>}
    </div>
  );
}

export function JobsGroup({ jobs, title }: { jobs: Job[]; title?: string }) {
  const t = useT();
  if (jobs.length === 0) return null;
  return (
    <SettingsGroup title={title ?? t("versions.jobs.title")}>
      {jobs.map((j) => (
        <JobCard key={j.id} j={j} />
      ))}
      <p className="px-1 text-caption text-fg-3">
        {t("versions.jobs.keepsRunning")}
      </p>
    </SettingsGroup>
  );
}

// ------------------------------------------------------------- available

function stateText(e: CatalogEntry) {
  const t = getT();
  switch (e.state) {
    case "installed":
      return e.active ? t("versions.available.installedActive") : t("versions.available.installedReady");
    case "downloaded":
      return t("versions.available.downloaded");
    case "available":
      return e.size
        ? t("versions.available.notDownloadedSize", { size: formatSize(e.size) })
        : t("versions.available.notDownloaded");
  }
}

export const hasPackage = (packages: DownloadedPackage[] | undefined, name: string) =>
  !!packages?.some((p) => p.name === name);

export function useDeletePackage(key: Tool | "php") {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => deletePackage(key, name),
    onSettled: () => qc.invalidateQueries({ queryKey: key === "php" ? ["catalog"] : ["tool-catalog", key] }),
  });
}

type EntryActionProps = {
  e: { state: CatalogEntry["state"] };
  job?: Job;
  onInstall: () => void;
  busy: boolean;
  /** Set when the downloaded package of the version is still there. */
  onDeletePackage?: () => void;
};

export function EntryAction({ onDeletePackage, ...props }: EntryActionProps) {
  const t = useT();
  const action = <MainAction {...props} />;
  if (!onDeletePackage || props.job) return action;
  return (
    <div className="flex items-center gap-2">
      {action}
      <MoreMenu
        items={[
          { label: t("versions.available.deletePackage"), glyph: G.delete, danger: true, onSelect: onDeletePackage },
        ]}
      />
    </div>
  );
}

function MainAction({ e, job, onInstall, busy }: Omit<EntryActionProps, "onDeletePackage">) {
  const t = useT();
  if (job)
    return (
      <span className="text-caption text-fg-2">
        {job.status === "queued" ? t("common.stages.queued") : stageText(job.stage, job.tool)}
      </span>
    );
  switch (e.state) {
    case "installed":
      return (
        <span className="flex items-center gap-2 text-body text-fg-2">
          <StatusIcon status="ok" />
          {t("versions.available.installed")}
        </span>
      );
    case "downloaded":
      return (
        <Button variant="accent" disabled={busy} onClick={onInstall}>
          {t("versions.available.install")}
        </Button>
      );
    case "available":
      return (
        <Button variant="accent" disabled={busy} onClick={onInstall}>
          <FluentIcon glyph={G.download} />
          {t("versions.available.downloadInstall")}
        </Button>
      );
  }
}

function MinorGroup({
  minor,
  entries,
  jobs,
  packages,
}: {
  minor: string;
  entries: CatalogEntry[];
  jobs: Job[];
  packages?: DownloadedPackage[];
}) {
  const t = useT();
  const qc = useQueryClient();
  const drop = useDeletePackage("php");
  const deleter = (name: string) => (hasPackage(packages, name) ? () => drop.mutate(name) : undefined);
  const install = useMutation({
    mutationFn: installVersion,
    onSuccess: () => qc.invalidateQueries({ queryKey: ["jobs"] }),
  });
  const jobFor = (name: string) =>
    jobs.find((j) => j.name === name && (j.status === "queued" || j.status === "running"));
  const newest = entries[0];
  const installed = entries.filter((e) => e.state === "installed");
  const description = [
    installed.length
      ? t("versions.available.installedList", {
          count: installed.length,
          list: installed.map((e) => e.version).join(", "),
        })
      : t("versions.available.noneInstalled"),
    t("versions.available.patches", { count: entries.length }),
  ].join(" · ");
  return (
    <Expander
      icon={<FluentIcon glyph={G.code} size={20} />}
      title={`PHP ${minor}`}
      description={description}
      actions={
        newest &&
        (newest.state === "installed" ? (
          <span className="text-caption text-fg-2">
            {t("versions.available.newestInstalled", { version: newest.version })}
          </span>
        ) : (
          <div className="flex items-center gap-3">
            <span className="text-caption text-fg-2">
              {newest.version}
              {newest.state === "downloaded"
                ? ` · ${t("versions.available.downloadedTag")}`
                : newest.size
                  ? ` · ${formatSize(newest.size)}`
                  : ""}
            </span>
            <EntryAction
              e={newest}
              job={jobFor(newest.name)}
              busy={install.isPending}
              onInstall={() => install.mutate(newest.name)}
              onDeletePackage={deleter(newest.name)}
            />
          </div>
        ))
      }
    >
      {install.isError && (
        <ExpanderRow description={<span className="text-critical">{String(install.error)}</span>} />
      )}
      {drop.isError && <ExpanderRow description={<span className="text-critical">{String(drop.error)}</span>} />}
      {entries.map((e) => (
        <ExpanderRow
          key={e.name}
          title={
            <span className="flex items-center gap-2">
              PHP {e.version}
              <span className="text-caption text-fg-3">{e.compiler}</span>
              {e.latest && <span className="text-caption text-accent-fg">{t("versions.available.newest")}</span>}
            </span>
          }
          description={
            <span>
              {stateText(e)}
              {e.date ? ` · ${formatDate(`${e.date}T12:00:00`)}` : ""}
            </span>
          }
        >
          <EntryAction
            e={e}
            job={jobFor(e.name)}
            busy={install.isPending}
            onInstall={() => install.mutate(e.name)}
            onDeletePackage={deleter(e.name)}
          />
        </ExpanderRow>
      ))}
    </Expander>
  );
}

export function AvailableGroup({
  catalog,
  loading,
  refreshing,
  onRefresh,
  jobs,
}: {
  catalog?: CatalogView;
  loading: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  jobs: Job[];
}) {
  const t = useT();
  const groups = new Map<string, CatalogEntry[]>();
  for (const e of catalog?.entries ?? []) {
    const minor = e.version.split(".").slice(0, 2).join(".");
    groups.set(minor, [...(groups.get(minor) ?? []), e]);
  }
  const fetched = catalog?.fetched_at ? formatDateTime(catalog.fetched_at) : null;
  return (
    <SettingsGroup title={t("versions.available.title")}>
      <SettingsCard
        icon={<FluentIcon glyph={G.globe} size={20} />}
        title={t("versions.available.phpSource")}
        description={
          loading
            ? t("versions.available.loading")
            : fetched
              ? t("versions.available.listFrom", { date: fetched })
              : t("versions.available.noList")
        }
      >
        <Button disabled={refreshing} onClick={onRefresh}>
          <FluentIcon glyph={G.refresh} />
          {refreshing ? t("versions.available.refreshing") : t("versions.available.refresh")}
        </Button>
      </SettingsCard>
      {catalog?.error && (
        <InfoBar
          status="warning"
          title={t("versions.available.listFailed")}
          detail={catalog.error}
        >
          {fetched ? t("versions.available.showingSaved") : ""}
        </InfoBar>
      )}
      {[...groups.entries()].map(([minor, entries]) => (
        <MinorGroup key={minor} minor={minor} entries={entries} jobs={jobs} packages={catalog?.packages} />
      ))}
    </SettingsGroup>
  );
}
