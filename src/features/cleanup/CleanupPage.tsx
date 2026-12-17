// Limpeza screen (phase 11): what the projects and the Workbench keep that
// can be made again, how much it is and how much a removal frees for real
// (hard links to the pnpm store count only once). Nothing goes without a
// mark and a confirmation. Like Domínios e HTTPS, each part is one expander
// whose header says the total; the long lists (hundreds of node_modules)
// stay inside, one row per project.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { cancelJob, type Job } from "../../lib/api";
import {
  applyClean,
  type CleanCategory,
  type CleanItem,
  type CleanProject,
  type CleanReport,
  type CleanScan,
  type CleanupSettings,
  getCleanup,
  onCleanupChanged,
  openCleanupFolder,
  setCleanupSettings,
  startCleanScan,
} from "./api";
import { openProjectTerminal } from "../projects/api";
import { formatBytes, formatDateTime, formatDecimal } from "../../lib/format";
import { getT, type TextKey, useT } from "../../lib/i18n";
import { stagePercent, stageText } from "../../lib/stages";
import { cn } from "../../lib/utils";
import { FluentIcon, G } from "../../components/FluentIcon";
import {
  EmptyState,
  Expander,
  ExpanderRow,
  InfoBar,
  PageHeader,
  Segmented,
  SettingsCard,
  SettingsGroup,
} from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import type { Page } from "../../components/NavPane";
import { ProgressBar, useJobs } from "../../components/Downloads";
import { ToolPending } from "../../components/ToolParts";
import { Confirm } from "../../components/VersionDialogs";

/** The last analysis and report, kept current by `cleanup-changed`. */
export function useCleanup() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = onCleanupChanged(() => qc.invalidateQueries({ queryKey: ["cleanup"] }));
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return useQuery({ queryKey: ["cleanup"], queryFn: getCleanup });
}

/** The running (or queued) job of the Cleanup, if any. */
export function useCleanupJob(): Job | undefined {
  return useJobs().find((j) => j.tool === "cleanup" && (j.status === "running" || j.status === "queued"));
}

// ----------------------------------------------------------------- texts

const KIND: Record<string, TextKey | null> = {
  "node-modules": null,
  vendor: null,
  venv: "cleanup.kind.venv",
  pycache: "cleanup.kind.pycache",
  "build-output": "cleanup.kind.buildOutput",
  interrupted: "cleanup.kind.interrupted",
  "laravel-cache": "cleanup.kind.laravelCache",
  "laravel-views": "cleanup.kind.laravelViews",
  "laravel-sessions": "cleanup.kind.laravelSessions",
  "laravel-logs": "cleanup.kind.laravelLogs",
  "npm-cache": "cleanup.kind.npmCache",
  "pnpm-store": "cleanup.kind.pnpmStore",
  "pnpm-cache": "cleanup.kind.pnpmCache",
  "yarn-cache": "cleanup.kind.yarnCache",
  "yarn-berry-cache": "cleanup.kind.yarnBerryCache",
  "bun-cache": "cleanup.kind.bunCache",
  "deno-cache": "cleanup.kind.denoCache",
  "composer-cache": "cleanup.kind.composerCache",
  "pip-cache": "cleanup.kind.pipCache",
  "uv-cache": "cleanup.kind.uvCache",
  "downloads-old": "cleanup.kind.downloadsOld",
  "downloads-installed": "cleanup.kind.downloadsInstalled",
  "downloads-reused": "cleanup.kind.downloadsReused",
  "downloads-partial": "cleanup.kind.downloadsPartial",
  "downloads-bad": "cleanup.kind.downloadsBad",
  catalog: "cleanup.kind.catalog",
  "webview-cache": "cleanup.kind.webviewCache",
  "tmp-files": "cleanup.kind.tmpFiles",
  "php-sessions": "cleanup.kind.phpSessions",
  "tmp-other": "cleanup.kind.tmpOther",
  staging: "cleanup.kind.staging",
  "mysql-tmp": "cleanup.kind.mysqlTmp",
  "php-error-log": "cleanup.kind.phpErrorLog",
  "old-logs": "cleanup.kind.oldLogs",
  backups: "cleanup.kind.backups",
  "php-ini-backups": "cleanup.kind.phpIniBackups",
  "ssl-site": "cleanup.kind.sslSite",
  "composer-old-phar": "cleanup.kind.composerOldPhar",
  "new-project": "cleanup.kind.newProject",
};

function kindText(i: CleanItem) {
  if (i.category === "versions") return i.version ?? i.label;
  if (i.kind === "build-output" || i.kind === "interrupted") return i.label;
  if (i.kind === "node-modules") return "node_modules";
  if (i.kind === "vendor") return "vendor";
  const k = KIND[i.kind];
  return k ? getT()(k) : i.label;
}

function noteText(n: { code: string; detail?: string }) {
  const t = getT();
  switch (n.code) {
    case "no-lockfile":
      return t("cleanup.note.noLockfile");
    case "installed":
      return t("cleanup.note.installed");
    case "reused":
      return t("cleanup.note.reused");
    case "interrupted":
      return t("cleanup.note.interrupted");
    case "unknown":
      return t("cleanup.note.unknown");
    case "wanted-by":
      return t("cleanup.note.wantedBy", { by: n.detail ?? "" });
    case "in-use":
      return t("cleanup.note.inUse", { by: n.detail ?? "" });
    case "window-open":
      return t("cleanup.note.windowOpen");
    case "downloads-busy":
      return t("cleanup.note.downloadsBusy");
    case "mysql-running":
      return t("cleanup.note.mysqlRunning");
    case "new-project":
      return t("cleanup.note.newProject", { name: n.detail ?? "" });
    default:
      return n.code;
  }
}

const COMMAND: Record<string, string> = {
  "npm-cache": "npm cache clean --force",
  "pnpm-store": "pnpm store prune",
  "composer-cache": "composer clear-cache",
  "pip-cache": "pip cache purge",
  "uv-cache": "uv cache clean",
};

function howText(i: CleanItem) {
  const t = getT();
  switch (i.removal.how) {
    case "permanent":
      return t("cleanup.how.permanent");
    case "trash":
      return t("cleanup.how.trash");
    case "command":
      return COMMAND[i.kind] ?? t("cleanup.how.command");
    default:
      return t("cleanup.how.suggestion");
  }
}

/** The reasons of the core (English, as the CLI prints them), in the
 * language of the UI. */
function reasonText(r: string) {
  const t = getT();
  const rules: [RegExp, (m: RegExpMatchArray) => string][] = [
    [/^in use: a program file is loaded by (.+)$/, (m) => t("cleanup.reason.loadedBy", { program: m[1] })],
    [/^in use: a file inside is open, or a program works in this folder$/, () => t("cleanup.reason.openInside")],
    [/^tracked by git$/, () => t("cleanup.reason.git")],
    [/^already gone$/, () => t("cleanup.reason.gone")],
    [/^cancelled$/, () => t("cleanup.reason.cancelled")],
    [/^not removable now$/, () => t("cleanup.reason.notNow")],
    [/^partly removed, the rest is in (.+?): (.+)$/, (m) => t("cleanup.reason.partly", { dir: m[1], why: m[2] })],
    [
      /^could not move (.+?) to the Recycle Bin: (\d+) MB is more than the Recycle Bin of its drive holds \((\d+) MB\); left in place$/,
      (m) => t("cleanup.reason.binTooSmall", { size: m[2], holds: m[3] }),
    ],
    [/^could not move (.+?) to the Recycle Bin: (.+)$/, (m) => t("cleanup.reason.binFailed", { why: m[2] })],
    [/^exit code (-?\d+): (.*)$/, (m) => t("cleanup.reason.exitCode", { code: m[1], output: m[2] })],
  ];
  for (const [re, f] of rules) {
    const m = r.match(re);
    if (m) return f(m);
  }
  return r
    .replace(/in use by another process \(sharing violation\)/g, t("cleanup.reason.sharing"))
    .replace(/access denied \(in use, or a loaded program file\)/g, t("cleanup.reason.denied"));
}

/** "1,2 GB · sai 57 MB" (the second only when it differs). */
function sizeLine(bytes: number, freeable: number) {
  const a = formatBytes(bytes);
  return Math.abs(bytes - freeable) > bytes * 0.02 && bytes > 0
    ? `${a} · ${getT()("cleanup.frees", { size: formatBytes(freeable) })}`
    : a;
}

function days(n: number | undefined) {
  const t = getT();
  return n === undefined ? t("cleanup.idle.none") : n === 0 ? t("cleanup.idle.today") : t("cleanup.idle.days", { count: n });
}

// ----------------------------------------------------------------- selection

type Sel = {
  has: (id: string) => boolean;
  set: (ids: string[], on: boolean) => void;
};

/** An item can be chosen: not a suggestion; blocked only by the window. */
const choosable = (i: CleanItem) =>
  i.removal.how !== "suggestion" && (!i.blocked || i.blocked.code === "window-open");

function Check({
  items,
  sel,
  label,
}: {
  items: CleanItem[];
  sel: Sel;
  label: string;
}) {
  const ok = items.filter(choosable);
  const on = ok.filter((i) => sel.has(i.id)).length;
  return (
    <input
      type="checkbox"
      className="relative"
      aria-label={label}
      disabled={ok.length === 0}
      checked={ok.length > 0 && on === ok.length}
      ref={(el) => {
        if (el) el.indeterminate = on > 0 && on < ok.length;
      }}
      onChange={(e) => sel.set(ok.map((i) => i.id), e.target.checked)}
    />
  );
}

const sum = (items: CleanItem[], f: (i: CleanItem) => number) => items.reduce((a, i) => a + f(i), 0);

/** " · depois: <command>" under a row. */
function Reinstall({ cmd }: { cmd: string }) {
  const t = useT();
  return (
    <>
      {" "}· {t("cleanup.after")} <span className="selectable text-mono">{cmd}</span>
    </>
  );
}

// ----------------------------------------------------------------- rows

function ItemRow({ i, sel, project }: { i: CleanItem; sel: Sel; project?: boolean }) {
  const t = useT();
  const notes = [i.note, i.blocked].filter(Boolean).map((n) => noteText(n!));
  const entries = i.target.kind === "entries" ? i.target.paths.length : 0;
  return (
    <ExpanderRow
      title={
        <label className="flex items-center gap-3">
          <Check items={[i]} sel={sel} label={kindText(i)} />
          <span className={cn(project && "text-mono")}>{kindText(i)}</span>
        </label>
      }
      description={
        <>
          {sizeLine(i.size.bytes, i.size.freeable)}
          {entries > 1 && ` · ${t("cleanup.items", { count: entries })}`} · {howText(i)}
          {i.reinstall && <Reinstall cmd={i.reinstall} />}
          {notes.length > 0 && <span className="text-caution"> · {notes.join(" · ")}</span>}
        </>
      }
    />
  );
}

/** One project inside a category: a row with its items and their total. */
function ProjectRow({ p, items, sel }: { p: CleanProject | undefined; items: CleanItem[]; sel: Sel }) {
  const t = useT();
  const name = p?.name ?? items[0].project ?? "";
  const notes = items.flatMap((i) => [i.note, i.blocked]).filter(Boolean).map((n) => noteText(n!));
  const terminal = t("cleanup.openTerminalTitle");
  return (
    <ExpanderRow
      title={
        <label className="flex items-center gap-3">
          <Check items={items} sel={sel} label={name} />
          <span>{name}</span>
          {p?.site && <span className="text-caption text-fg-3">{t("cleanup.site")}</span>}
        </label>
      }
      description={
        <>
          <span className="text-mono">{items.map((i) => i.label).join(", ")}</span> ·{" "}
          {sizeLine(sum(items, (i) => i.size.bytes), sum(items, (i) => i.size.freeable))} · {days(p?.idleDays)}
          {items[0].reinstall && (
            <Reinstall cmd={[...new Set(items.map((i) => i.reinstall).filter(Boolean))].join(", ")} />
          )}
          {notes.length > 0 && <span className="text-caution"> · {[...new Set(notes)].join(" · ")}</span>}
        </>
      }
    >
      {p && (
        <Button onClick={() => openProjectTerminal(p.path, null)} title={terminal} aria-label={terminal}>
          <FluentIcon glyph={G.terminal} />
        </Button>
      )}
    </ExpanderRow>
  );
}

function CategoryExpander({
  icon,
  title,
  empty,
  items,
  sel,
  byProject,
  projects,
  children,
}: {
  icon: string;
  title: string;
  empty: string;
  items: CleanItem[];
  sel: Sel;
  byProject?: boolean;
  projects?: CleanProject[];
  children?: ReactNode;
}) {
  const t = useT();
  if (items.length === 0)
    return <SettingsCard icon={<FluentIcon glyph={icon} size={20} />} title={title} description={empty} />;
  const marked = items.filter((i) => sel.has(i.id));
  const groups = new Map<string, CleanItem[]>();
  if (byProject) for (const i of items) groups.set(i.project ?? "", [...(groups.get(i.project ?? "") ?? []), i]);
  return (
    <Expander
      icon={<FluentIcon glyph={icon} size={20} />}
      title={title}
      description={[
        byProject ? t("cleanup.projects", { count: groups.size }) : t("cleanup.items", { count: items.length }),
        sizeLine(sum(items, (i) => i.size.bytes), sum(items, (i) => i.size.freeable)),
        marked.length
          ? t("cleanup.marked", { size: formatBytes(sum(marked, (i) => i.size.freeable)) })
          : t("cleanup.nothingMarked"),
      ].join(" · ")}
      actions={<Check items={items} sel={sel} label={t("cleanup.mark", { what: title })} />}
    >
      {children}
      {byProject
        ? [...groups.entries()].map(([path, its]) => (
            <ProjectRow key={path} p={projects?.find((p) => p.path === path)} items={its} sel={sel} />
          ))
        : items.map((i) => <ItemRow key={i.id} i={i} sel={sel} />)}
    </Expander>
  );
}

// ----------------------------------------------------------------- report

function ReportExpander({ r, onDismiss }: { r: CleanReport; onDismiss: () => void }) {
  const t = useT();
  const removed = r.results.filter((x) => x.outcome === "removed");
  const kept = r.results.filter((x) => x.outcome !== "removed");
  const freed = r.freeAfter - r.freeBefore;
  const again = new Map<string, string>();
  for (const x of removed) if (x.project && x.reinstall) again.set(x.project, x.reinstall);
  const hide = t("cleanup.report.hide");
  return (
    <Expander
      defaultOpen={kept.length > 0}
      icon={<FluentIcon glyph={G.check} size={20} />}
      title={[
        t("cleanup.report.title", { when: formatDateTime(r.when), count: removed.length }),
        kept.length ? t("cleanup.report.kept", { count: kept.length }) : null,
      ]
        .filter(Boolean)
        .join(", ")}
      description={[
        t("cleanup.report.estimated", {
          estimated: formatBytes(r.estimated),
          freed: freed >= 0 ? formatBytes(freed) : `-${formatBytes(-freed)}`,
        }),
        r.cancelled ? t("cleanup.report.cancelled") : null,
      ]
        .filter(Boolean)
        .join(" · ")
        .concat(`. ${t("cleanup.report.bin")}`)}
      actions={
        <>
          <StatusIcon status={kept.length ? "warning" : "ok"} />
          <Button onClick={onDismiss} title={hide} aria-label={hide}>
            <FluentIcon glyph={G.dismiss} />
          </Button>
        </>
      }
    >
      {kept.map((x) => (
        <ExpanderRow
          key={x.id}
          title={t("cleanup.report.stayed", {
            what: x.project ? `${x.label} (${x.project.split("\\").pop()})` : x.label,
          })}
          description={<span className="selectable">{reasonText(x.reason ?? "")}</span>}
        />
      ))}
      {[...again.entries()].map(([p, cmd]) => (
        <ExpanderRow
          key={p}
          title={t("cleanup.report.backTo", { project: p.split("\\").pop() ?? p })}
          description={<span className="selectable text-mono">{cmd}</span>}
        >
          <Button onClick={() => openProjectTerminal(p, null)}>
            <FluentIcon glyph={G.terminal} />
            {t("cleanup.openTerminal")}
          </Button>
        </ExpanderRow>
      ))}
    </Expander>
  );
}

// ----------------------------------------------------------------- settings

function SettingsExpander({ s }: { s: CleanupSettings }) {
  const t = useT();
  const qc = useQueryClient();
  const [draft, setDraft] = useState(s);
  const [roots, setRoots] = useState(s.roots.join("\n"));
  const save = useMutation({
    mutationFn: () =>
      setCleanupSettings({
        ...draft,
        roots: roots
          .split("\n")
          .map((r) => r.trim())
          .filter(Boolean),
      }),
    onSettled: () => qc.invalidateQueries({ queryKey: ["cleanup"] }),
  });
  const num = (key: "idleDays" | "backupDays" | "reminderGb", label: string, unit: string) => (
    <ExpanderRow title={label}>
      <input
        type="number"
        className="textbox w-20 text-right"
        aria-label={label}
        min={key === "reminderGb" ? 0 : 1}
        value={draft[key]}
        onChange={(e) => setDraft({ ...draft, [key]: Math.max(0, Number(e.target.value) || 0) })}
      />
      <span className="w-10 text-body text-fg-2">{unit}</span>
    </ExpanderRow>
  );
  const daysUnit = t("cleanup.settings.daysUnit");
  return (
    <Expander
      icon={<FluentIcon glyph={G.settings} size={20} />}
      title={t("cleanup.settings.title")}
      description={t("cleanup.settings.description", { days: s.backupDays, gb: s.reminderGb })}
    >
      {num("idleDays", t("cleanup.settings.idleDays"), daysUnit)}
      {num("backupDays", t("cleanup.settings.backupDays"), daysUnit)}
      {num("reminderGb", t("cleanup.settings.reminderGb"), "GB")}
      <ExpanderRow title={t("cleanup.settings.roots")} description={t("cleanup.settings.rootsDescription")}>
        <textarea
          className="textbox h-16 w-72 py-1 text-mono text-caption"
          aria-label={t("cleanup.settings.roots")}
          spellCheck={false}
          value={roots}
          onChange={(e) => setRoots(e.target.value)}
        />
      </ExpanderRow>
      <ExpanderRow>
        {save.isError && <span className="text-caption text-critical">{String(save.error)}</span>}
        <Button variant="accent" disabled={save.isPending} onClick={() => save.mutate()}>
          {t("web.sites.save")}
        </Button>
      </ExpanderRow>
    </Expander>
  );
}

// ----------------------------------------------------------------- page

const TOOL_PAGE: Record<string, [Page, string]> = {
  "php-version": ["php", "PHP"],
  "node-version": ["node", "Node"],
  "pnpm-version": ["pnpm", "pnpm"],
  "yarn-version": ["yarn", "Yarn"],
  "bun-version": ["bun", "Bun"],
  "deno-version": ["deno", "Deno"],
  "mysql-version": ["mysql", "MySQL"],
  "mailpit-version": ["mail", "Mailpit"],
  "nginx-version": ["nginx", "Nginx"],
};

function initial(s: CleanScan, idle: number | null): Set<string> {
  return new Set(
    s.items
      .filter((i) => i.marked && choosable(i))
      .filter((i) => {
        if (idle === null || !i.project) return true;
        const p = s.projects.find((p) => p.path === i.project);
        return (p?.idleDays ?? Infinity) >= idle;
      })
      .map((i) => i.id),
  );
}

export function CleanupPage({ onOpen }: { onOpen: (p: Page) => void }) {
  const t = useT();
  const qc = useQueryClient();
  const q = useCleanup();
  const job = useCleanupJob();
  const [byProject, setByProject] = useState(false);
  const [onlyIdle, setOnlyIdle] = useState(false);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [confirm, setConfirm] = useState(false);
  const [hideReport, setHideReport] = useState<string | null>(null);
  const scan = q.data?.scan ?? null;
  const settings = q.data?.settings;
  const idle = onlyIdle && settings ? settings.idleDays : null;

  useEffect(() => {
    if (scan) setChosen(initial(scan, idle));
    // A new analysis (or a filter change) starts from the marks of the core.
  }, [scan?.at, scan?.items.length, idle]); // eslint-disable-line react-hooks/exhaustive-deps

  const sel: Sel = useMemo(
    () => ({
      has: (id) => chosen.has(id),
      set: (ids, on) =>
        setChosen((prev) => {
          const n = new Set(prev);
          for (const id of ids) if (on) n.add(id);
          else n.delete(id);
          return n;
        }),
    }),
    [chosen],
  );

  const act = useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["jobs"] });
      qc.invalidateQueries({ queryKey: ["cleanup"] });
    },
  });

  const scanButton = (
    <CommandBar
      primary={[
        {
          label: scan ? t("cleanup.scanAgain") : t("cleanup.scan"),
          glyph: G.refresh,
          accent: !scan,
          disabled: !!job || act.isPending,
          onClick: () => act.mutate(startCleanScan),
        },
      ]}
    />
  );

  if (q.isPending) return <ToolPending />;
  if (q.isError) return <ToolPending error={q.error} />;

  const items = scan?.items ?? [];
  const visible = items.filter((i) => {
    if (idle === null || !i.project) return true;
    const p = scan!.projects.find((p) => p.path === i.project);
    return (p?.idleDays ?? Infinity) >= idle;
  });
  const of = (...cats: CleanCategory[]) => visible.filter((i) => cats.includes(i.category));
  const marked = items.filter((i) => chosen.has(i.id));
  const later = marked.filter((i) => i.blocked?.code === "window-open");
  const now = marked.filter((i) => !i.blocked);
  const perm = now.filter((i) => i.removal.how === "permanent" || i.removal.how === "command");
  const bin = now.filter((i) => i.removal.how === "trash");
  const report = q.data?.report;
  const showReport = report && report.when !== hideReport && (!scan || report.when >= scan.when);
  const archive = scan?.archive ?? [];
  const backupDays = settings?.backupDays ?? 30;

  return (
    <>
      <PageHeader subtitle={t("cleanup.subtitle")} commands={scanButton} />
      <div className="flex flex-col gap-1 pb-6">
        {act.isError && <InfoBar status="error" title={t("web.failed")} detail={String(act.error)} />}
        {job && (
          <SettingsCard
            icon={<FluentIcon glyph={G.sync} size={20} />}
            title={job.kind === "clean-run" ? t("cleanup.running") : t("cleanup.scanning")}
            description={
              <div className="flex flex-col gap-1 pt-1">
                <span>{job.status === "queued" ? t("cleanup.queued") : stageText(job.stage, "cleanup")}</span>
                <ProgressBar value={job.status === "queued" ? 0 : stagePercent(job.stage)} />
              </div>
            }
          >
            <Button onClick={() => act.mutate(() => cancelJob(job.id))}>{t("common.actions.cancel")}</Button>
          </SettingsCard>
        )}
        {showReport && <ReportExpander r={report} onDismiss={() => setHideReport(report.when)} />}

        {!scan && !job && (
          <EmptyState glyph={G.disk} title={t("cleanup.noScan")} description={t("cleanup.noScanText")} action={scanButton} />
        )}

        {scan && (
          <>
            <SettingsCard
              icon={<FluentIcon glyph={G.disk} size={20} />}
              title={t("cleanup.canFree", {
                size: formatBytes(
                  sum(
                    items.filter((i) => i.marked && !i.blocked && i.removal.how !== "suggestion"),
                    (i) => i.size.freeable,
                  ),
                ),
              })}
              description={t("cleanup.scanLine", {
                when: formatDateTime(scan.when),
                seconds: formatDecimal(scan.tookMs / 1000),
                free: formatBytes(scan.freeBytes),
                count: scan.projects.length,
              })}
            >
              <label className="flex items-center gap-2 text-body text-fg-2">
                <input type="checkbox" checked={onlyIdle} onChange={(e) => setOnlyIdle(e.target.checked)} />
                {t("cleanup.onlyIdle", { count: settings?.idleDays ?? 30 })}
              </label>
              <Segmented
                label={t("cleanup.group")}
                value={byProject ? "project" : "category"}
                onChange={(v) => setByProject(v === "project")}
                options={[
                  { value: "category", label: t("cleanup.byCategory") },
                  { value: "project", label: t("cleanup.byProject") },
                ]}
              />
            </SettingsCard>

            <SettingsGroup title={t("common.pages.projects.title")}>
              {byProject ? (
                (() => {
                  const projItems = of("deps", "build", "laravel");
                  const paths = [...new Set(projItems.map((i) => i.project!))];
                  if (paths.length === 0)
                    return (
                      <EmptyState
                        glyph={G.folder}
                        title={t("cleanup.cat.projectsEmpty")}
                        description={t("cleanup.cat.projectsEmptyText")}
                      />
                    );
                  return paths.map((path) => {
                    const its = projItems.filter((i) => i.project === path);
                    const p = scan.projects.find((x) => x.path === path);
                    return (
                      <Expander
                        key={path}
                        icon={<FluentIcon glyph={p?.site ? G.globe : G.folder} size={20} />}
                        title={p?.name ?? path}
                        description={[
                          sizeLine(sum(its, (i) => i.size.bytes), sum(its, (i) => i.size.freeable)),
                          days(p?.idleDays),
                          p?.managers.join(", ") || t("cleanup.noManager"),
                          p?.git ? null : t("cleanup.noGit"),
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                        actions={<Check items={its} sel={sel} label={p?.name ?? path} />}
                      >
                        {its.map((i) => (
                          <ItemRow key={i.id} i={i} sel={sel} project />
                        ))}
                        {p && (
                          <ExpanderRow
                            title={t("cleanup.terminalRow")}
                            description={<span className="selectable text-mono">{p.path}</span>}
                          >
                            <Button onClick={() => openProjectTerminal(p.path, null)}>
                              <FluentIcon glyph={G.terminal} />
                              {t("cleanup.openTerminal")}
                            </Button>
                          </ExpanderRow>
                        )}
                      </Expander>
                    );
                  });
                })()
              ) : (
                <>
                  <CategoryExpander
                    icon={G.package}
                    title={t("cleanup.cat.deps")}
                    empty={t("cleanup.cat.depsEmpty")}
                    items={of("deps")}
                    sel={sel}
                    byProject
                    projects={scan.projects}
                  >
                    <ExpanderRow description={t("cleanup.cat.depsText")} />
                  </CategoryExpander>
                  <CategoryExpander
                    icon={G.apps}
                    title={t("cleanup.cat.build")}
                    empty={t("cleanup.cat.buildEmpty")}
                    items={of("build")}
                    sel={sel}
                    byProject
                    projects={scan.projects}
                  >
                    <ExpanderRow description={t("cleanup.cat.buildText")} />
                  </CategoryExpander>
                  <CategoryExpander
                    icon={G.code}
                    title={t("cleanup.cat.laravel")}
                    empty={t("cleanup.cat.laravelEmpty")}
                    items={of("laravel")}
                    sel={sel}
                    byProject
                    projects={scan.projects}
                  >
                    <ExpanderRow description={t("cleanup.cat.laravelText")} />
                  </CategoryExpander>
                </>
              )}
            </SettingsGroup>

            <SettingsGroup title="Workbench">
              <CategoryExpander
                icon={G.package}
                title={t("cleanup.cat.tools")}
                empty={t("cleanup.cat.toolsEmpty")}
                items={of("npm", "pnpm", "yarn", "bun", "deno", "composer", "python")}
                sel={sel}
              >
                <ExpanderRow description={t("cleanup.cat.toolsText")} />
              </CategoryExpander>
              <CategoryExpander
                icon={G.download}
                title={t("cleanup.cat.downloads")}
                empty={t("cleanup.cat.downloadsEmpty")}
                items={of("downloads")}
                sel={sel}
              >
                <ExpanderRow description={t("cleanup.cat.downloadsText")} />
              </CategoryExpander>
              <CategoryExpander
                icon={G.apps}
                title={t("cleanup.cat.window")}
                empty={t("cleanup.cat.windowEmpty")}
                items={of("webview")}
                sel={sel}
              />
            </SettingsGroup>

            <SettingsGroup title={t("cleanup.cat.tempGroup")}>
              <CategoryExpander
                icon={G.file}
                title={t("cleanup.cat.temp")}
                empty={t("cleanup.cat.tempEmpty")}
                items={of("temp", "logs")}
                sel={sel}
              >
                <ExpanderRow description={t("cleanup.cat.tempText")} />
              </CategoryExpander>
              <CategoryExpander
                icon={G.undo}
                title={t("cleanup.cat.backups")}
                empty={t("cleanup.cat.backupsEmpty", { count: backupDays })}
                items={of("backups")}
                sel={sel}
              >
                <ExpanderRow description={t("cleanup.cat.backupsText", { count: backupDays })} />
              </CategoryExpander>
            </SettingsGroup>

            <SettingsGroup title={t("cleanup.cat.versionsGroup")}>
              {(() => {
                const vs = of("versions");
                if (vs.length === 0)
                  return (
                    <SettingsCard
                      icon={<FluentIcon glyph={G.library} size={20} />}
                      title={t("cleanup.cat.versions")}
                      description={t("cleanup.cat.versionsEmpty")}
                    />
                  );
                return (
                  <Expander
                    icon={<FluentIcon glyph={G.library} size={20} />}
                    title={t("cleanup.cat.versionsCount", { count: vs.length })}
                    description={`${formatBytes(sum(vs, (i) => i.size.bytes))} · ${t("cleanup.cat.versionsText")}`}
                  >
                    {vs.map((i) => {
                      const page = TOOL_PAGE[i.kind];
                      return (
                        <ExpanderRow
                          key={i.id}
                          title={i.version}
                          description={`${formatBytes(i.size.bytes)}${i.note ? ` · ${noteText(i.note)}` : ""}`}
                        >
                          {page && (
                            <Button onClick={() => onOpen(page[0])}>
                              {t("cleanup.cat.openScreen", { screen: page[1] })}
                            </Button>
                          )}
                        </ExpanderRow>
                      );
                    })}
                  </Expander>
                );
              })()}
              {of("leftovers").length > 0 && (
                <CategoryExpander
                  icon={G.lock}
                  title={t("cleanup.cat.leftovers")}
                  empty=""
                  items={of("leftovers")}
                  sel={sel}
                >
                  <ExpanderRow description={t("cleanup.cat.leftoversText")} />
                </CategoryExpander>
              )}
              {archive.length > 0 && (
                <SettingsCard
                  icon={<FluentIcon glyph={G.folder} size={20} />}
                  title={`_archive: ${formatBytes(archive.reduce((a, x) => a + x.bytes, 0))}`}
                  description={t("cleanup.cat.archive", { count: archive.length })}
                >
                  <Button onClick={() => act.mutate(() => openCleanupFolder(`${scan.root}\\_archive`))}>
                    <FluentIcon glyph={G.folder} />
                    {t("web.sites.openFolder")}
                  </Button>
                </SettingsCard>
              )}
            </SettingsGroup>
          </>
        )}

        {settings && (
          <SettingsGroup title={t("common.pages.settings.title")}>
            <SettingsExpander key={JSON.stringify(settings)} s={settings} />
          </SettingsGroup>
        )}
      </div>

      {scan && (
        <div className="sticky bottom-0 mb-4 flex items-center gap-4 rounded-control border border-control-stroke bg-dialog px-4 py-3 shadow-[0_8px_16px_rgba(0,0,0,0.14)]">
          <div className="min-w-0 flex-1">
            <div className="text-body-strong">
              {marked.length === 0
                ? t("cleanup.bar.nothing")
                : t("cleanup.bar.marked", {
                    count: marked.length,
                    size: formatBytes(sum(now, (i) => i.size.freeable)),
                  })}
            </div>
            <div className="text-caption text-fg-2">
              {t("cleanup.bar.split", {
                permanent: formatBytes(sum(perm, (i) => i.size.freeable)),
                bin: formatBytes(sum(bin, (i) => i.size.freeable)),
              })}
              {later.length > 0 && ` · ${t("cleanup.bar.later")}`}
            </div>
          </div>
          <Button variant="accent" disabled={marked.length === 0 || !!job} onClick={() => setConfirm(true)}>
            <FluentIcon glyph={G.delete} />
            {t("cleanup.bar.clean")}
          </Button>
        </div>
      )}

      <Confirm
        open={confirm}
        onClose={() => setConfirm(false)}
        title={t("cleanup.confirm.title")}
        description={t("cleanup.confirm.description", { size: formatBytes(sum(now, (i) => i.size.freeable)) })}
        confirm={t("cleanup.confirm.button")}
        canConfirm={marked.length > 0}
        busy={act.isPending}
        done={false}
        onConfirm={() => {
          act.mutate(() => applyClean(now.map((i) => i.id), later.length > 0));
          setConfirm(false);
        }}
      >
        <ul className="flex flex-col gap-1 text-body">
          {perm.length > 0 && (
            <li>
              <span className="text-body-strong">
                {t("cleanup.confirm.permanent", { size: formatBytes(sum(perm, (i) => i.size.freeable)) })}
              </span>{" "}
              {t("cleanup.confirm.permanentText", {
                count: perm.length,
                list:
                  [...new Set(perm.map((i) => i.reinstall).filter(Boolean))].slice(0, 4).join(", ") ||
                  t("cleanup.confirm.nothingToReinstall"),
              })}
            </li>
          )}
          {bin.length > 0 && (
            <li>
              <span className="text-body-strong">
                {t("cleanup.confirm.bin", { size: formatBytes(sum(bin, (i) => i.size.freeable)) })}
              </span>{" "}
              {t("cleanup.confirm.binText", { count: bin.length })}
            </li>
          )}
          {later.length > 0 && <li>{t("cleanup.confirm.later")}</li>}
        </ul>
      </Confirm>
    </>
  );
}

// ----------------------------------------------------------------- dashboard

/** The "Espaço" card of the Painel: the last analysis, without cleaning. */
export function SpaceCard({ onOpen }: { onOpen: () => void }) {
  const t = useT();
  const q = useCleanup();
  const job = useCleanupJob();
  const scan = q.data?.scan;
  const reminder = q.data?.settings.reminderGb ?? 5;
  const free = scan
    ? scan.items.filter((i) => i.marked && !i.blocked && i.removal.how !== "suggestion").reduce((a, i) => a + i.size.freeable, 0)
    : 0;
  const big = reminder > 0 && free >= reminder * 1024 ** 3;
  return (
    <SettingsCard
      icon={<FluentIcon glyph={G.disk} size={20} />}
      title={
        job
          ? job.kind === "clean-run"
            ? t("cleanup.space.running")
            : t("cleanup.space.scanning")
          : scan
            ? t("cleanup.space.canFree", { size: formatBytes(free) })
            : t("cleanup.space.noScan")
      }
      description={
        scan
          ? t("cleanup.space.description", { when: formatDateTime(scan.when), free: formatBytes(scan.freeBytes) })
          : t("cleanup.space.noScanText")
      }
      className={cn(big && !job && "border-caution")}
    >
      {big && !job && <StatusIcon status="warning" />}
      <Button onClick={onOpen}>{t("cleanup.space.open")}</Button>
    </SettingsCard>
  );
}
