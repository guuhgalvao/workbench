// The cards of the dashboard: each one reads data the app already has
// (services, state, web, projects, queue, Limpeza, DNS) and opens the screen
// with the details. Revision 0.17.x: the services are compact rows with a
// toggle, the versions can be switched from a "…", and the Diagnóstico is
// said by the status card on top, not by a card.
import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { copyText, getState, type Snapshot, type Tool, useToolVersion, useVersion } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { type Page, PAGE } from "../../lib/pages";
import { cn } from "../../lib/utils";
import { type ExternalService, onServicesChanged } from "./api";
import { getConflicts } from "../doctor/api";
import { findingCommand, findingText } from "../doctor/text";
import { getProjects } from "../projects/api";
import { isProblem, issueText } from "../projects/ProjectsPage";
import { getWeb, stopShare } from "../web/api";
import { DnsCard } from "../web/DnsParts";
import { SharedNow, useShares } from "../web/ShareParts";
import { SpaceCard } from "../cleanup/CleanupPage";
import { JobCard, useJobs } from "../../components/Downloads";
import { FluentIcon, G } from "../../components/FluentIcon";
import { AppIcon } from "../../components/icons/AppIcon";
import { InfoBar, SettingsCard } from "../../components/Settings";
import { MoreMenu, useRowMenu, type MenuItem } from "../../components/settings/MoreMenu";
import { useServices } from "../../components/ServiceCard";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { ServiceRow } from "./ServiceRow";
import type { CardId } from "./layout";

type Open = (page: Page) => void;

/** A muted line for a card with nothing to show. */
function Quiet({ children }: { children: React.ReactNode }) {
  return <p className="rounded-control border border-card-stroke bg-card px-4 py-3 text-body text-fg-2">{children}</p>;
}

/** The rows of a card: one box, a thin line between them. */
export function ListBox({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <div className={cn("divide-y divide-divider overflow-hidden rounded-control border border-card-stroke bg-card", className)}>
      {children}
    </div>
  );
}

/** Where each card's "Abrir" goes (`null`: the card has no screen of its own). */
export const CARD_PAGE: Record<CardId, Page | null> = {
  services: null,
  versions: "php",
  sites: "sites",
  projects: "projects",
  downloads: null,
  doctor: "doctor",
  space: "cleanup",
  dns: "domains",
  conflicts: "doctor",
  windows: "doctor",
};

// ------------------------------------------------------------- services

export function ServicesCard({ onOpen }: { onOpen: Open }) {
  const t = useT();
  const q = useServices();
  const v = q.data;
  if (q.isError) return <Quiet>{t("dashboard.services.readFailed")}</Quiet>;
  if (!v) return null;
  return (
    <>
      {v.pipeError && (
        <InfoBar status="warning" title={t("dashboard.services.pipeError")}>
          <span className="selectable text-mono">{v.pipeError}</span>
        </InfoBar>
      )}
      <ListBox>
        {v.services
          .filter((s) => !s.key.startsWith("php-") && !s.key.startsWith("share-"))
          .map((s) => (
            <ServiceRow
              key={s.key}
              s={s}
              groups={s.key === "nginx" ? v.services.filter((g) => g.key.startsWith("php-")) : []}
              autostart={!!v.autostart[s.key]}
              installed={!!v.installed[s.key]}
              onOpen={onOpen}
            />
          ))}
      </ListBox>
    </>
  );
}

// ------------------------------------------------------------- versions

type Option = { label: string; active: boolean; apply: () => Promise<Snapshot> };

/** The runtimes of the terminals, with the version in use and, in the "…",
 * the installed ones to switch to (what the submenus of the tray do). The
 * versions of the services are on the rows of the services card. */
export function VersionsCard({ onOpen }: { onOpen: Open }) {
  const t = useT();
  const qc = useQueryClient();
  const st = useQuery({ queryKey: ["state"], queryFn: getState });
  const swap = useMutation({
    mutationFn: (f: () => Promise<Snapshot>) => f(),
    onSuccess: (snap) => qc.setQueryData(["state"], snap),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
    },
  });
  const s = st.data;
  if (st.isError) return <Quiet>{t("dashboard.versions.readFailed")}</Quiet>;
  if (!s) return null;
  const tool = (id: Tool, snap: Snapshot["node"]): Option[] =>
    snap.versions.map((x) => ({ label: x.version, active: x.active, apply: () => useToolVersion(id, x.name) }));
  const rows: { page: Page; title: string; active: string | null; problem: string | null; any: boolean; options: Option[] }[] = [
    {
      page: "php",
      title: "PHP",
      active: s.active,
      problem: s.active_problem,
      any: s.builds.length > 0,
      options: s.builds.map((b) => ({ label: b.version, active: b.active, apply: () => useVersion(b.name) })),
    },
    { page: "node", title: "Node", active: s.node.active, problem: s.node.activeProblem, any: s.node.versions.length > 0, options: tool("node", s.node) },
    { page: "pnpm", title: "pnpm", active: s.pnpm.active, problem: s.pnpm.activeProblem, any: s.pnpm.versions.length > 0, options: tool("pnpm", s.pnpm) },
    { page: "yarn", title: "Yarn", active: s.yarn.active, problem: s.yarn.activeProblem, any: s.yarn.versions.length > 0, options: tool("yarn", s.yarn) },
    { page: "bun", title: "Bun", active: s.bun.active, problem: s.bun.activeProblem, any: s.bun.versions.length > 0, options: tool("bun", s.bun) },
    { page: "deno", title: "Deno", active: s.deno.active, problem: s.deno.activeProblem, any: s.deno.versions.length > 0, options: tool("deno", s.deno) },
    { page: "python", title: "Python", active: s.python.active, problem: s.python.activeProblem, any: s.python.versions.length > 0, options: tool("python", s.python) },
    { page: "uv", title: "uv", active: s.uv.active, problem: s.uv.activeProblem, any: s.uv.versions.length > 0, options: tool("uv", s.uv) },
    { page: "java", title: "Java", active: s.java.active, problem: s.java.activeProblem, any: s.java.versions.length > 0, options: tool("java", s.java) },
    { page: "composer", title: "Composer", active: s.composer.active, problem: s.composer.activeProblem, any: s.composer.versions.length > 0, options: tool("composer", s.composer) },
    { page: "git", title: "Git", active: s.git.active, problem: s.git.activeProblem, any: s.git.versions.length > 0, options: tool("git", s.git) },
  ];
  // Optional, and only of the databases of the projects: shown once installed.
  if (s.sqlite.versions.length > 0)
    rows.push({ page: "sqlite", title: "SQLite", active: s.sqlite.active, problem: s.sqlite.activeProblem, any: true, options: tool("sqlite", s.sqlite) });
  return (
    <>
      <ListBox>
        {rows.map((r) => (
          <VersionRow key={r.page} r={r} busy={swap.isPending} onOpen={onOpen} onSwap={(o) => swap.mutate(o.apply)} />
        ))}
      </ListBox>
      {swap.isError && <InfoBar status="error" title={t("dashboard.versions.failed")} detail={String(swap.error)} />}
    </>
  );
}

function VersionRow({
  r,
  busy,
  onOpen,
  onSwap,
}: {
  r: { page: Page; title: string; active: string | null; problem: string | null; any: boolean; options: Option[] };
  busy: boolean;
  onOpen: Open;
  onSwap: (o: Option) => void;
}) {
  const t = useT();
  const menu = useRowMenu();
  const items: MenuItem[] = r.options.map((o) => ({
    label: o.label,
    checked: o.active,
    disabled: busy,
    onSelect: () => !o.active && onSwap(o),
  }));
  return (
    <div className="flex items-center pr-1" onContextMenu={items.length ? menu.onContextMenu : undefined}>
      <button
        type="button"
        onClick={() => onOpen(r.page)}
        className="flex min-h-11 min-w-0 flex-1 items-center gap-3 px-4 text-start hover:bg-subtle-hover active:bg-subtle-pressed"
      >
        <AppIcon name={PAGE[r.page].icon} size={20} />
        <span className="flex-1 truncate text-body">{r.title}</span>
        {r.problem && <StatusIcon status="warning" size={12} />}
        {r.active ? (
          <span className="text-mono text-fg-2">{r.active}</span>
        ) : (
          <span className="text-caption text-fg-3">
            {r.any ? t("dashboard.versions.noneActive") : t("dashboard.versions.noneInstalled")}
          </span>
        )}
      </button>
      {items.length > 0 ? (
        <MoreMenu items={items} menu={menu} label={t("dashboard.versions.change", { name: r.title })} />
      ) : (
        <span className="size-8 shrink-0" />
      )}
    </div>
  );
}

// ------------------------------------------------------------- sites

export function SitesCard({ onOpen }: { onOpen: Open }) {
  const t = useT();
  const qc = useQueryClient();
  const web = useQuery({ queryKey: ["web"], queryFn: getWeb });
  const shares = useShares();
  const stop = useMutation({
    mutationFn: stopShare,
    onSettled: () => qc.invalidateQueries({ queryKey: ["shares"] }),
  });
  const w = web.data;
  if (!w) return null;
  const bad = w.sites.filter((s) => s.problems.length > 0);
  return (
    <>
      <SettingsCard
        compact
        icon={<FluentIcon glyph={G.globe} size={16} />}
        title={t("dashboard.sites.count", { count: w.sites.length })}
        description={
          !w.nginxInstalled
            ? t("dashboard.sites.noNginx")
            : bad.length
              ? t("dashboard.sites.withProblems", { count: bad.length })
              : t("dashboard.sites.allGood")
        }
        onClick={() => onOpen("sites")}
      >
        {bad.length > 0 && <StatusIcon status="warning" />}
      </SettingsCard>
      {bad.slice(0, 4).map((s) => (
        <SettingsCard
          key={s.name}
          compact
          className="ms-9"
          title={s.name}
          description={t("dashboard.sites.problems", { count: s.problems.length })}
          onClick={() => onOpen("sites")}
        >
          <StatusIcon status="warning" size={12} />
        </SettingsCard>
      ))}
      <SharedNow
        shares={shares.data ?? []}
        onStop={(site) => stop.mutate(site)}
        stopping={stop.isPending ? stop.variables : undefined}
      />
    </>
  );
}

// ------------------------------------------------------------- projects

export function ProjectsCard({ onOpen }: { onOpen: Open }) {
  const t = useT();
  const q = useQuery({ queryKey: ["projects"], queryFn: getProjects, staleTime: 30_000 });
  if (!q.data) return null;
  const pending = q.data.filter((p) => p.issues.some(isProblem));
  if (pending.length === 0)
    return <Quiet>{t("dashboard.projects.none", { count: q.data.length })}</Quiet>;
  return (
    <>
      {pending.slice(0, 5).map((p) => (
        <SettingsCard
          key={p.folder}
          compact
          icon={<FluentIcon glyph={G.folder} size={16} />}
          title={p.name}
          description={issueText(p.issues.find(isProblem)!)}
          onClick={() => onOpen("projects")}
        >
          <StatusIcon status="warning" size={12} />
        </SettingsCard>
      ))}
      {pending.length > 5 && (
        <Button variant="subtle" className="self-start" onClick={() => onOpen("projects")}>
          {t("dashboard.projects.all", { count: pending.length })}
        </Button>
      )}
    </>
  );
}

// ------------------------------------------------------------- downloads

/** The queue; the page only shows the card while there is something in it. */
export function DownloadsCard() {
  const jobs = useJobs().filter((j) => j.status === "queued" || j.status === "running");
  return (
    <>
      {jobs.map((j) => (
        <JobCard key={j.id} j={j} />
      ))}
    </>
  );
}

// ------------------------------------------------------------- space, DNS

export function SpaceTile({ onOpen }: { onOpen: Open }) {
  return <SpaceCard onOpen={() => onOpen("cleanup")} />;
}

export function DnsTile({ onOpen }: { onOpen: Open }) {
  return <DnsCard onOpen={() => onOpen("domains")} />;
}

// ----------------------------------------------------------- conflicts

/** What gets in the way of the Workbench; read again when a service changes. */
export function useConflicts() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = onServicesChanged(() => {
      qc.invalidateQueries({ queryKey: ["conflicts"] });
    });
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return useQuery({ queryKey: ["conflicts"], queryFn: getConflicts });
}

/** The errors and warnings, with the command that takes care of each; the
 * notes are only counted. The page shows the card only with a problem. */
export function ConflictsCard() {
  const t = useT();
  const all = useConflicts().data ?? [];
  const problems = all.filter((f) => f.severity !== "info");
  const notes = all.length - problems.length;
  return (
    <>
      <ListBox>
        {problems.map((f, i) => {
          const text = findingText(f);
          const command = findingCommand(f);
          return (
            <div key={i} className="flex items-start gap-3 px-4 py-3">
              <StatusIcon status={f.severity} size={14} className="mt-[3px]" />
              <div className="min-w-0 flex-1">
                <div className="text-body">{text.title}</div>
                {text.subject && <div className="selectable text-mono break-all text-fg-2">{text.subject}</div>}
                {command && (
                  <Button variant="standard" className="mt-2" onClick={() => copyText(command)}>
                    {t("doctor.finding.copyCommand")}
                  </Button>
                )}
              </div>
            </div>
          );
        })}
      </ListBox>
      {notes > 0 && <p className="px-1 text-caption text-fg-2">{t("dashboard.conflicts.notes", { count: notes })}</p>}
    </>
  );
}

// ------------------------------------------------------------- windows

function WindowsServiceRow({ w }: { w: ExternalService }) {
  const t = useT();
  return (
    <SettingsCard
      compact
      icon={<FluentIcon glyph={G.server} size={16} />}
      title={w.display}
      description={[
        w.running ? t("common.service.state.running") : t("common.service.state.stopped"),
        w.automatic ? t("dashboard.windows.automatic") : t("dashboard.windows.manual"),
        w.listens.length ? w.listens.join(", ") : null,
      ]
        .filter(Boolean)
        .join(" · ")}
    >
      <StatusIcon status={w.running ? "ok" : "info"} />
    </SettingsCard>
  );
}

/** The Windows services that matter; the page shows the card only when
 * there is one (`windowsList`). */
export const windowsList = (all: ExternalService[] | undefined) => all?.filter((w) => w.running || w.automatic) ?? [];

export function WindowsCard() {
  const t = useT();
  const q = useServices();
  if (!q.data) return null;
  return (
    <>
      {windowsList(q.data.windows).map((w) => (
        <WindowsServiceRow key={w.name} w={w} />
      ))}
      <p className="px-1 text-caption text-fg-2">{t("dashboard.windows.note")}</p>
    </>
  );
}
