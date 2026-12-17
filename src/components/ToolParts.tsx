// What the Node and pnpm screens share: the version cards, the update and
// remove dialogs, the versions available for download and the integration card.
import { useEffect, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  applyToolRemove,
  applyToolUpdate,
  type DownloadedPackage,
  getToolCatalog,
  installToolVersion,
  type Job,
  openToolFolder,
  openToolTerminal,
  planToolRemove,
  type ToolRemovePlan,
  planToolUpdate,
  pythonVenvsUsing,
  type Tool,
  type ToolCatalogView,
  type ToolEntry,
  type ToolSnapshot,
  type ToolVersion,
  type UpdateHint,
  useToolVersion,
} from "../lib/api";
import { formatDate, formatDateTime, formatNumber, formatSize } from "../lib/format";
import { getT, type TextKey, useT } from "../lib/i18n";
import { scrollToSection } from "../lib/navigation";
import { cn } from "../lib/utils";
import { FluentIcon, G } from "./FluentIcon";
import { Expander, ExpanderRow, InfoBar, LoadingState, PageHeader, SettingsCard, SettingsGroup } from "./Settings";
import { CommandBar } from "./settings/CommandBar";
import { MoreMenu, useRowMenu, type MenuItem } from "./settings/MoreMenu";
import { StatusIcon } from "./StatusIcon";
import { Button } from "./ui/button";
import { EntryAction, folderLabel, hasPackage, useDeletePackage } from "./Downloads";
import { Confirm, List, Loading, PackageChoice } from "./VersionDialogs";

const label = (t: Tool) =>
  ({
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
  })[t];
const glyph = (t: Tool) =>
  ({
    node: G.library,
    pnpm: G.package,
    mysql: G.server,
    mailpit: G.mail,
    nginx: G.network,
    postgresql: G.server,
    cloudflared: G.globe,
    composer: G.package,
    git: G.devTools,
    python: G.devTools,
    uv: G.package,
    yarn: G.package,
    bun: G.package,
    deno: G.devTools,
    java: G.devTools,
    sqlite: G.disk,
  })[t];
/** Where the versions come from and how each download is checked. */
/** The tools with a terminal on their versions (the others have only the folder). */
const hasTerminal = (t: Tool) => ["node", "python", "yarn", "bun", "deno", "java", "sqlite"].includes(t);
/** The `tool` argument of `open_tool_terminal` (Node is the default). */
const terminalTool = (t: Tool) => (t === "node" ? undefined : t);
const source = (tool: Tool) => getT()(`versions.tool.source.${tool}` as TextKey);
const date = (d: string) => (d ? formatDate(`${d}T12:00:00`) : "");

export function useCatalog(tool: Tool) {
  const qc = useQueryClient();
  const catalog = useQuery({
    queryKey: ["tool-catalog", tool],
    queryFn: () => getToolCatalog(tool, false),
    staleTime: 60_000,
  });
  const refresh = useMutation({
    mutationFn: () => getToolCatalog(tool, true),
    onSuccess: (c) => qc.setQueryData(["tool-catalog", tool], c),
  });
  return { catalog, refresh };
}

// ------------------------------------------------------------- installed

function ToolCard({
  tool,
  v,
  lts,
  update,
  switching,
  onUse,
  onUpdate,
  onRemove,
  onDeletePackage,
  only,
}: {
  tool: Tool;
  v: ToolVersion;
  /** It is the only version installed. */
  only: boolean;
  lts?: string | null;
  update?: UpdateHint;
  switching: boolean;
  onUse: () => void;
  onUpdate: () => void;
  onRemove: () => void;
  /** Set when its downloaded package is still there. */
  onDeletePackage?: () => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const menu = useRowMenu();
  const action = useMutation({ mutationFn: (f: () => Promise<void>) => f() });
  // One main action on the row (update, or use); the rest is in the "…".
  const items: MenuItem[] = [
    { label: t("versions.tool.openFolder"), glyph: G.folder, onSelect: () => action.mutate(() => openToolFolder(tool, v.name)) },
    ...(hasTerminal(tool)
      ? [
          {
            label: t("versions.tool.openTerminal"),
            glyph: G.terminal,
            onSelect: () =>
              action.mutate(() => openToolTerminal(v.name, terminalTool(tool))),
          },
        ]
      : []),
    {
      label: t("versions.tool.copyPath"),
      glyph: G.copy,
      onSelect: () => action.mutate(() => navigator.clipboard.writeText(v.dir)),
    },
    ...(onDeletePackage
      ? [{ label: t("versions.available.deletePackage"), glyph: G.delete, danger: true, onSelect: onDeletePackage }]
      : []),
    {
      label: t("versions.tool.moveToTrash"),
      glyph: G.delete,
      danger: true,
      // The active one stays while there is another to switch to.
      disabled: v.active && !only,
      onSelect: onRemove,
    },
  ];
  const parts = [
    lts ? `LTS ${lts}` : null,
    v.npm ? `npm ${v.npm}` : null,
    v.pip ? `pip ${v.pip}` : null,
    v.build ? `build ${v.build}` : null,
    tool === "node" ? t("versions.tool.globals", { count: v.globals.length }) : null,
    tool === "python" && v.globals.length > 0 ? t("versions.tool.packages", { count: v.globals.length }) : null,
  ].filter(Boolean);
  return (
    <div className="flex flex-col gap-1" onContextMenu={menu.onContextMenu}>
    <Expander
      open={open}
      onOpenChange={setOpen}
      icon={<FluentIcon glyph={glyph(tool)} size={20} />}
      title={`${label(tool)} ${v.version}`}
      description={
        <>
          {parts.join(" · ") || (tool === "mysql" ? "winx64" : tool === "nginx" ? "Windows (nginx.org)" : "win-x64")}
          {v.problem && <span className="text-caution"> · {v.problem}</span>}
        </>
      }
      actions={
        <>
          {update && (
            <Button onClick={onUpdate} title={t("versions.tool.installsBeside", { version: update.version })}>
              <FluentIcon glyph={G.sync} />
              {t("versions.tool.updateTo", { version: update.version })}
            </Button>
          )}
          {v.active ? (
            <span className="flex items-center gap-2 text-body text-fg-2">
              <StatusIcon status="ok" />
              {t("versions.tool.active")}
            </span>
          ) : (
            <Button variant="accent" disabled={switching} onClick={onUse}>
              {t("versions.tool.use")}
            </Button>
          )}
          <MoreMenu items={items} menu={menu} />
        </>
      }
    >
      {open && (
        <div>
          <ExpanderRow
            title={t("versions.tool.folder")}
            description={<span className="selectable text-mono break-all">{v.dir}</span>}
          />
          {tool === "python" && (
            <ExpanderRow
              title={t("versions.tool.pipPackages")}
              description={
                v.globals.length ? (
                  <span className="selectable text-mono">{v.globals.join(", ")}</span>
                ) : (
                  t("versions.tool.pipNone")
                )
              }
            />
          )}
          {tool === "node" && (
            <ExpanderRow
              title={t("versions.tool.npmGlobals")}
              description={
                v.globals.length ? (
                  <span className="selectable text-mono">{v.globals.join(", ")}</span>
                ) : (
                  t("versions.tool.npmNone")
                )
              }
            />
          )}
        </div>
      )}
    </Expander>
    {action.isError && <InfoBar status="error" title={t("common.service.failedAction")} detail={String(action.error)} />}
    </div>
  );
}

// ------------------------------------------------------------- dialogs

function ToolUpdateDialog({
  tool,
  name,
  onClose,
}: {
  tool: Tool;
  name: string | null;
  onClose: () => void;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [useNew, setUseNew] = useState(true);
  const [keepOld, setKeepOld] = useState(false);
  const plan = useQuery({
    queryKey: ["tool-update-plan", tool, name],
    queryFn: () => planToolUpdate(tool, name!),
    enabled: name !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const p = plan.data;
  const switchTo = !!p?.active && useNew;
  const canRemove = !p?.active || switchTo;
  const removeOld = canRemove && !keepOld;
  const apply = useMutation({
    mutationFn: () => applyToolUpdate(tool, name!, switchTo, removeOld),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["jobs"] });
      onClose();
    },
  });
  useEffect(() => {
    if (name === null) {
      setUseNew(true);
      setKeepOld(false);
      apply.reset();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name]);
  const r = p?.install.release;
  return (
    <Confirm
      open={name !== null}
      onClose={onClose}
      title={
        r
          ? t("versions.tool.updateTitle", { tool: label(tool), version: r.version })
          : t("versions.dialogs.update.title")
      }
      description={t("versions.dialogs.update.description")}
      confirm={t("versions.dialogs.update.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p}
      busy={apply.isPending}
      done={false}
    >
      <Loading q={plan} what={t("versions.dialogs.planning")} />
      {plan.isSuccess && !p && <p className="text-body">{t("versions.dialogs.update.newest")}</p>}
      {p && r && (
        <>
          <div className="text-body">
            <p>
              {folderLabel(tool, p.from)} → {label(tool)} {r.version}
            </p>
            <p className="text-caption text-fg-2">
              {p.install.zipReady ? t("versions.dialogs.update.zipReady") : source(tool)}
              {tool === "node" && ` ${t("versions.tool.npmrcCarried")}`}
            </p>
          </div>
          <List
            title={
              tool === "python"
                ? t("versions.tool.pipLeft")
                : t("versions.tool.globalsLeft")
            }
            items={p.globals}
            tone="warning"
          />
          <div className="flex flex-col gap-2">
            {p.active && (
              <label className="flex items-center gap-2 text-body">
                <input type="checkbox" checked={useNew} onChange={(e) => setUseNew(e.target.checked)} />
                {t("versions.dialogs.update.useNew")}
              </label>
            )}
            <label className={cn("flex items-center gap-2 text-body", !canRemove && "text-fg-disabled")}>
              <input
                type="checkbox"
                checked={removeOld}
                disabled={!canRemove}
                onChange={(e) => setKeepOld(!e.target.checked)}
              />
              {t("versions.dialogs.update.trashOld", { name: folderLabel(tool, p.from) })}
            </label>
          </div>
        </>
      )}
      {apply.isError && (
        <InfoBar status="error" title={t("versions.dialogs.queueFailed")} detail={String(apply.error)} />
      )}
    </Confirm>
  );
}

/** What goes along with the removal (the only version, or a Python line). */
function Leftovers({ tool, plan }: { tool: Tool; plan: ToolRemovePlan }) {
  const t = useT();
  const l = plan.leftovers;
  const items = [
    ...l.vars.map((name) => t("versions.tool.leftVar", { name })),
    ...l.launchers.map((path) => t("versions.tool.leftLauncher", { path })),
    ...l.lineLinks.map((path) => t("versions.tool.leftLine", { path })),
    ...(l.defaultManager ? [t("versions.tool.leftManager")] : []),
  ];
  return (
    <>
      <List title={t("versions.tool.alsoRemoved")} items={items} />
      {l.neededBy.map((other) => (
        <p key={other} className="text-body text-caution">
          {t("versions.tool.neededBy", { other: label(other), name: label(tool) })}
        </p>
      ))}
    </>
  );
}

function ToolRemoveDialog({ tool, name, onClose }: { tool: Tool; name: string | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const plan = useQuery({
    queryKey: ["tool-remove-plan", tool, name],
    queryFn: () => planToolRemove(tool, name!),
    enabled: name !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const [removePackage, setRemovePackage] = useState(true);
  const apply = useMutation({
    mutationFn: () => applyToolRemove(tool, name!, !removePackage),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["tool-catalog"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
    },
  });
  useEffect(() => {
    if (name === null) apply.reset();
    setRemovePackage(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name]);
  const venvs = useQuery({
    queryKey: ["python-venvs-using", name],
    queryFn: () => pythonVenvsUsing(name!),
    enabled: tool === "python" && name !== null,
    gcTime: 0,
    retry: false,
  });
  const p = plan.data;
  return (
    <Confirm
      open={name !== null}
      onClose={onClose}
      title={
        p
          ? t("versions.tool.removeTitle", { tool: label(tool), version: p.version })
          : t("versions.dialogs.remove.title")
      }
      description={apply.isSuccess ? t("versions.dialogs.remove.done") : t("versions.dialogs.remove.description")}
      confirm={t("versions.dialogs.remove.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p && !apply.isError}
      busy={apply.isPending}
      done={apply.isSuccess}
    >
      <Loading q={plan} what={t("versions.dialogs.remove.measuring")} />
      {p && !apply.isSuccess && (
        <div className="text-body">
          <p className="selectable text-mono break-all">{p.dir}</p>
          <p className="text-caption text-fg-2">
            {t("versions.dialogs.remove.size", { size: formatSize(p.bytes), files: formatNumber(p.files) })}
          </p>
          {p.only_build && (
            <p className="mt-2 text-caution">
              {t("versions.tool.onlyOptional", { tool, name: label(tool) })}
            </p>
          )}
        </div>
      )}
      {p && !apply.isSuccess && <Leftovers tool={tool} plan={p} />}
      {p && !apply.isSuccess && (
        <PackageChoice bytes={p.package_bytes} remove={removePackage} onChange={setRemovePackage} />
      )}
      {p && !apply.isSuccess && (venvs.data?.length ?? 0) > 0 && (
        <List
          title={t("versions.tool.venvsBreak")}
          items={venvs.data!.map((v) => v.dir)}
          tone="warning"
        />
      )}
      {apply.isError && (
        <InfoBar status="error" title={t("versions.dialogs.remove.failed")} detail={String(apply.error)} />
      )}
      {apply.isSuccess && (
        <InfoBar status="ok" title={t("versions.tool.inTrash")}>
          {t("versions.tool.restorable")}
        </InfoBar>
      )}
    </Confirm>
  );
}

/** The installed versions of a tool, with "Usar esta" and the dialogs. */
export function ToolVersions({
  tool,
  title,
  snap,
  catalog,
  ltsOf,
  children,
}: {
  tool: Tool;
  title: string;
  snap: ToolSnapshot;
  catalog?: ToolCatalogView;
  ltsOf?: (version: string) => string | null | undefined;
  children?: ReactNode;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [updating, setUpdating] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const drop = useDeletePackage(tool);
  const use = useMutation({
    mutationFn: (name: string) => useToolVersion(tool, name),
    onSuccess: (s) => {
      qc.setQueryData(["state"], s);
      qc.invalidateQueries({ queryKey: ["doctor"] });
      qc.invalidateQueries({ queryKey: ["tool-catalog"] });
    },
  });
  return (
    <>
      {use.isError && (
        <div className="mt-3">
          <InfoBar status="error" title={t("versions.tool.switchFailed")} detail={String(use.error)} />
        </div>
      )}
      {drop.isError && (
        <div className="mt-3">
          <InfoBar status="error" title={t("versions.available.deletePackageFailed")} detail={String(drop.error)} />
        </div>
      )}
      <SettingsGroup title={title}>
        {snap.versions.length === 0 && (
          <SettingsCard
            icon={<FluentIcon glyph={G.info} size={20} />}
            title={t("versions.tool.noVersions", { dir: snap.dir })}
            description={t("versions.tool.pickBelow")}
          />
        )}
        {snap.versions.map((v) => (
          <ToolCard
            key={v.name}
            tool={tool}
            v={v}
            only={snap.versions.length === 1}
            lts={ltsOf?.(v.version)}
            update={catalog?.updates.find((u) => u.from === v.name)}
            switching={use.isPending}
            onUse={() => use.mutate(v.name)}
            onUpdate={() => setUpdating(v.name)}
            onRemove={() => setRemoving(v.name)}
            onDeletePackage={hasPackage(catalog?.packages, v.name) ? () => drop.mutate(v.name) : undefined}
          />
        ))}
        {children}
      </SettingsGroup>
      <ToolUpdateDialog tool={tool} name={updating} onClose={() => setUpdating(null)} />
      <ToolRemoveDialog tool={tool} name={removing} onClose={() => setRemoving(null)} />
    </>
  );
}

/** The header of a tool page: the active version and its junction. */
export function ToolHeader({ tool, snap }: { tool: Tool; snap: ToolSnapshot }) {
  const t = useT();
  const active = snap.versions.find((v) => v.active);
  const run = useMutation({ mutationFn: (f: () => Promise<void>) => f() });
  const terminal = !!active && hasTerminal(tool);
  return (
    <>
      <PageHeader
        subtitle={
          snap.active ? (
            <>
              {t("versions.tool.activeOf", { tool: label(tool), version: snap.active })}
              <span className="text-fg-3"> · bin\{tool}\current</span>
            </>
          ) : (
            (snap.activeProblem ?? t("versions.tool.noneActive", { tool: label(tool) }))
          )
        }
        commands={
          <CommandBar
            primary={[
              // One version only (Git): the update is on its row, not a list below.
              ...(tool === "git" && snap.versions.length > 0
                ? []
                : [
                    {
                      label: t("versions.tool.installVersion"),
                      glyph: G.download,
                      accent: true,
                      onClick: () => scrollToSection(t("versions.available.title")),
                    },
                  ]),
              ...(terminal
                ? [
                    {
                      label: t("versions.tool.terminalBtn"),
                      title: t("versions.tool.terminal"),
                      glyph: G.terminal,
                      onClick: () =>
                        run.mutate(() => openToolTerminal(active.name, terminalTool(tool))),
                    },
                  ]
                : []),
            ]}
            more={
              active
                ? [{ label: t("versions.tool.openFolder"), glyph: G.folder, onSelect: () => run.mutate(() => openToolFolder(tool, active.name)) }]
                : []
            }
          />
        }
      />
      {run.isError && (
        <div className="mt-3">
          <InfoBar status="error" title={t("common.service.failedAction")} detail={String(run.error)} />
        </div>
      )}
    </>
  );
}

/** A tool page while the state loads, or when it could not be read. */
export function ToolPending({ error }: { error?: unknown }) {
  const t = useT();
  return (
    <>
      <PageHeader />
      {error ? (
        <InfoBar status="error" title={t("common.states.readFailed")} detail={String(error)} />
      ) : (
        <LoadingState />
      )}
    </>
  );
}

/** "Versões do Node". */
export const versionsTitle = (tool: Tool) => getT()("versions.tool.versionsOf", { tool: label(tool) });

/** "Integração com este PC", for the items of one tool. */
export function ToolIntegration({
  items,
  ok,
  onShowDoctor,
}: {
  items: { name: string; present: boolean }[];
  ok: string;
  onShowDoctor: () => void;
}) {
  const t = useT();
  const missing = items.filter((i) => !i.present);
  return (
    <SettingsGroup title={t("versions.tool.integration")}>
      <SettingsCard
        icon={<FluentIcon glyph={G.plug} size={20} />}
        title={missing.length === 0 ? t("versions.tool.integrated") : t("versions.tool.incomplete")}
        description={
          missing.length === 0
            ? ok
            : t("versions.tool.missing", {
                items: missing.map((i) => i.name.replace(" (junction)", ` (${t("versions.tool.junction")})`)).join(", "),
              })
        }
      >
        {missing.length === 0 ? <StatusIcon status="ok" /> : <Button onClick={onShowDoctor}>{t("versions.tool.showDoctor")}</Button>}
      </SettingsCard>
    </SettingsGroup>
  );
}

// ------------------------------------------------------------- available

function entryState(e: ToolEntry) {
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

function LineGroup({
  tool,
  title,
  entries,
  jobs,
  packages,
}: {
  tool: Tool;
  title: string;
  entries: ToolEntry[];
  jobs: Job[];
  packages?: DownloadedPackage[];
}) {
  const t = useT();
  const qc = useQueryClient();
  const drop = useDeletePackage(tool);
  const deleter = (name: string) => (hasPackage(packages, name) ? () => drop.mutate(name) : undefined);
  const install = useMutation({
    mutationFn: (name: string) => installToolVersion(tool, name),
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
    newest.date
      ? t("versions.tool.newestFrom", { date: date(newest.date) })
      : t("versions.tool.newestIs", { version: newest.version }),
  ].join(" · ");
  return (
    <Expander
      icon={<FluentIcon glyph={glyph(tool)} size={20} />}
      title={title}
      description={description}
      actions={
        newest.state === "installed" ? (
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
        )
      }
    >
      {install.isError && <ExpanderRow description={<span className="text-critical">{String(install.error)}</span>} />}
      {drop.isError && <ExpanderRow description={<span className="text-critical">{String(drop.error)}</span>} />}
      {entries.map((e) => (
        <ExpanderRow
          key={e.name}
          title={
            <span className="flex items-center gap-2">
              {label(tool)} {e.version}
              {e.npm && <span className="text-caption text-fg-3">npm {e.npm}</span>}
              {e.minPhp && <span className="text-caption text-fg-3">PHP {e.minPhp}+</span>}
              {e.until && (
                <span className="text-caption text-caution">
                  {t("versions.tool.supportUntil", { date: date(e.until) })}
                </span>
              )}
              {e.security && <span className="text-caption text-caution">{t("versions.tool.security")}</span>}
            </span>
          }
          description={`${entryState(e)} · ${date(e.date)}`}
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

export function AvailableTool({
  tool,
  catalog,
  loading,
  refreshing,
  onRefresh,
  jobs,
}: {
  tool: Tool;
  catalog?: ToolCatalogView;
  loading: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  jobs: Job[];
}) {
  const t = useT();
  const groups = new Map<string, { title: string; entries: ToolEntry[] }>();
  for (const e of catalog?.entries ?? []) {
    const major = e.version.split(".")[0];
    const minor = e.version.split(".").slice(0, 2).join(".");
    const line =
      tool === "mysql" || tool === "nginx" || tool === "python" || tool === "uv" || tool === "bun" || tool === "deno"
        ? minor
        : tool === "cloudflared" || tool === "git"
          ? "all"
          : tool === "composer"
            ? e.channel === "lts"
              ? "lts"
              : e.channel === "mainline"
                ? "preview"
                : major
            : major;
    const title =
      tool === "python" || tool === "uv" || tool === "bun" || tool === "deno"
        ? `${label(tool)} ${minor}`
        : tool === "nginx"
        ? `Nginx ${minor} · ${e.channel === "mainline" ? "mainline" : t("versions.tool.stable")}`
        : tool === "cloudflared"
        ? "cloudflared"
        : tool === "git"
        ? "Git"
        : tool === "sqlite"
        ? `SQLite ${major}`
        : tool === "composer"
        ? e.channel === "lts"
          ? `Composer ${e.version.split(".").slice(0, 2).join(".")} · LTS`
          : e.channel === "mainline"
            ? t("versions.tool.preview")
            : `Composer ${major}`
        : tool === "yarn"
        ? major === "1"
          ? t("versions.tool.yarnClassic")
          : `Yarn ${major}`
        : tool === "java"
        ? `Java ${major} · ${e.lts ? "LTS" : "Current"}`
        : tool === "pnpm" || tool === "mailpit" || tool === "postgresql"
        ? `${label(tool)} ${major}`
        : tool === "mysql"
          ? `MySQL ${minor} · LTS`
          : e.channel === "lts"
            ? `Node ${major} · LTS ${e.lts ?? ""}`
            : e.channel === "current"
              ? `Node ${major} · Current`
              : `Node ${major}`;
    const g = groups.get(line) ?? { title, entries: [] };
    g.entries.push(e);
    groups.set(line, g);
  }
  const fetched = catalog?.fetched_at ? formatDateTime(catalog.fetched_at) : null;
  return (
    <>
      <SettingsCard
        icon={<FluentIcon glyph={G.globe} size={20} />}
        title={t(`versions.tool.catalog.${tool}` as TextKey)}
        description={
          loading
            ? t("versions.available.loading")
            : fetched
              ? t("versions.tool.listFrom", { date: fetched, checksum: t(`versions.tool.checksum.${tool}` as TextKey) })
              : t("versions.available.noList")
        }
      >
        <Button disabled={refreshing} onClick={onRefresh}>
          <FluentIcon glyph={G.refresh} />
          {refreshing ? t("versions.available.refreshing") : t("versions.available.refresh")}
        </Button>
      </SettingsCard>
      {catalog?.error && (
        <InfoBar status="warning" title={t("versions.available.listFailed")} detail={catalog.error}>
          {fetched ? t("versions.available.showingSaved") : ""}
        </InfoBar>
      )}
      {[...groups.entries()].map(([major, g]) => (
        <LineGroup
          key={major}
          tool={tool}
          title={g.title}
          entries={g.entries}
          jobs={jobs}
          packages={catalog?.packages}
        />
      ))}
    </>
  );
}
