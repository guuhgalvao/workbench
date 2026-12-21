// Painel, the start page (phase 17, revised in 0.17.x): the command bar
// (Novo projeto, Terminal and the rest in the "…"), a status card that says
// in one line how the environment is, and two columns: the services as
// compact rows with a toggle, under them the projects with pending items and
// the sites; and, on the right, the active versions, queue, space, DNS and
// Windows services.
// "Personalizar" shows or hides cards; what is hidden is kept in
// `data\settings.json` (`dashboard`, written by `set_dashboard`).
import { type ReactNode, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { type AppSettings, getAppSettings, getState, setDashboardSetting } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { type Page } from "../../lib/pages";
import { startAllServices, stopAllServices } from "./api";
import { runDoctor } from "../doctor/api";
import { openMailbox } from "../mail/api";
import { openTerminal } from "../php/api";
import { startCleanScan } from "../cleanup/api";
import { useJobs } from "../../components/Downloads";
import { FluentIcon, G } from "../../components/FluentIcon";
import { AppIcon } from "../../components/icons/AppIcon";
import { InfoBar, PageHeader } from "../../components/Settings";
import { UpdateBar } from "../selfupdate/UpdateParts";
import { CommandBar } from "../../components/settings/CommandBar";
import { MoreMenu, type MenuItem } from "../../components/settings/MoreMenu";
import { useServices } from "../../components/ServiceCard";
import { StatusIcon, type Status } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import {
  CARD_PAGE,
  ConflictsCard,
  DnsTile,
  DownloadsCard,
  ProjectsCard,
  ServicesCard,
  SitesCard,
  SpaceTile,
  VersionsCard,
  WindowsCard,
  windowsList,
  useConflicts,
} from "./cards";
import { CARD_ICON, CustomizeDialog } from "./Customize";
import { type CardId, LEFT, RIGHT } from "./layout";
import { useFeatures } from "../../lib/features";

type Open = (page: Page) => void;

function body(id: CardId, onOpen: Open): ReactNode {
  switch (id) {
    case "services":
      return <ServicesCard onOpen={onOpen} />;
    case "versions":
      return <VersionsCard onOpen={onOpen} />;
    case "sites":
      return <SitesCard onOpen={onOpen} />;
    case "projects":
      return <ProjectsCard onOpen={onOpen} />;
    case "downloads":
      return <DownloadsCard />;
    case "space":
      return <SpaceTile onOpen={onOpen} />;
    case "dns":
      return <DnsTile onOpen={onOpen} />;
    case "conflicts":
      return <ConflictsCard />;
    case "windows":
      return <WindowsCard />;
    case "doctor":
      return null;
  }
}

/** Start and stop every service, with the answer of the tray. */
function useAllServices() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => qc.invalidateQueries({ queryKey: ["services"] }),
  });
}

type All = ReturnType<typeof useAllServices>;

/** How the environment is, in one line: the services, Diagnóstico and the
 * queue, with the one button that fits (start all, or stop all). */
function StatusCard({ all, onOpen }: { all: All; onOpen: Open }) {
  const t = useT();
  const services = useServices();
  const doctor = useQuery({ queryKey: ["doctor"], queryFn: runDoctor });
  const jobs = useJobs().filter((j) => j.status === "queued" || j.status === "running");
  const v = services.data;
  if (!v) return null;
  const mine = v.services.filter((s) => !s.key.startsWith("php-") && !s.key.startsWith("share-") && v.installed[s.key]);
  const running = mine.filter((s) => s.state === "running").length;
  const errors = doctor.data?.filter((c) => c.state === "error").length ?? 0;
  const warnings = doctor.data?.filter((c) => c.state === "warning").length ?? 0;
  const status: Status = errors ? "error" : warnings ? "warning" : mine.length > 0 && running === 0 ? "info" : "ok";
  const headline = errors
    ? t("dashboard.status.errors", { count: errors })
    : warnings
      ? t("dashboard.status.warnings", { count: warnings })
      : mine.length === 0
        ? t("dashboard.status.noServices")
        : running === 0
          ? t("dashboard.status.stopped")
          : t("dashboard.status.ok");
  const line = [
    mine.length > 0 ? t("dashboard.status.running", { running, total: mine.length }) : null,
    jobs.length > 0 ? t("dashboard.status.jobs", { count: jobs.length }) : null,
  ].filter(Boolean);
  const startAll = running < mine.length;
  return (
    <section
      role="status"
      className="mt-4 flex flex-wrap items-center gap-x-4 gap-y-3 rounded-control border border-card-stroke bg-card px-4 py-3"
    >
      <StatusIcon status={status} size={24} />
      <div className="min-w-48 flex-1">
        <div className="text-body-strong">{headline}</div>
        {line.length > 0 && <div className="text-caption text-fg-2">{line.join(" · ")}</div>}
      </div>
      {(errors > 0 || warnings > 0) && (
        <Button variant="subtle" onClick={() => onOpen("doctor")}>
          {t("dashboard.status.viewDoctor")}
        </Button>
      )}
      {mine.length > 0 && (
        <Button
          variant={startAll ? "accent" : "standard"}
          disabled={all.isPending}
          onClick={() => all.mutate(startAll ? startAllServices : stopAllServices)}
        >
          <FluentIcon glyph={G.power} />
          {startAll ? t("dashboard.services.startAll") : t("dashboard.services.stopAll")}
        </Button>
      )}
    </section>
  );
}

/** One card: the title row (with "Abrir", or the menu of the card) and its content. */
function Panel({
  id,
  onOpen,
  menu,
  children,
}: {
  id: CardId;
  onOpen: Open;
  menu?: MenuItem[];
  children: ReactNode;
}) {
  const t = useT();
  const page = CARD_PAGE[id];
  return (
    <section aria-labelledby={`card-${id}`} className="flex min-w-0 flex-col gap-2">
      <div className="mt-5 flex min-h-8 items-center gap-2">
        <AppIcon name={CARD_ICON[id]} size={20} />
        <h2 id={`card-${id}`} className="min-w-0 flex-1 truncate text-body-strong">
          {t(`dashboard.cards.${id}`)}
        </h2>
        {page && (
          <Button variant="subtle" onClick={() => onOpen(page)}>
            {t("dashboard.open")}
          </Button>
        )}
        {menu && <MoreMenu items={menu} />}
      </div>
      {children}
    </section>
  );
}

export function ServicesPage({ onOpen }: { onOpen: Open }) {
  const t = useT();
  const qc = useQueryClient();
  const services = useServices();
  const st = useQuery({ queryKey: ["state"], queryFn: getState });
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: getAppSettings });
  const jobs = useJobs();
  const conflicts = useConflicts();
  const [customizing, setCustomizing] = useState(false);
  const all = useAllServices();
  const run = useMutation({ mutationFn: (f: () => Promise<unknown>) => f() });
  const save = useMutation({
    mutationFn: ({ order, hidden }: { order: string[]; hidden: string[] }) => setDashboardSetting(order, hidden),
    onMutate: ({ order, hidden }) => {
      qc.setQueryData<AppSettings>(["app-settings"], (s) => s && { ...s, dashboard: { order, hidden } });
    },
    onSuccess: (s) => qc.setQueryData<AppSettings>(["app-settings"], s),
  });

  // The order is no longer chosen, but what was saved is written back as it is.
  const savedOrder = settings.data?.dashboard?.order ?? [];
  const savedHidden = settings.data?.dashboard?.hidden ?? [];
  const hidden = new Set(savedHidden);
  const toggle = (id: CardId) =>
    save.mutate({
      order: savedOrder,
      hidden: hidden.has(id) ? savedHidden.filter((h) => h !== id) : [...savedHidden, id],
    });

  const v = services.data;
  // `open_terminal` takes the folder of the build, not its version.
  const php = st.data?.builds.find((b) => b.active)?.name ?? null;
  const anyInstalled = !!v && Object.values(v.installed).some(Boolean);
  const anyActive = !!v?.services.some((s) => s.state !== "stopped" && s.state !== "failed");
  const queued = jobs.some((j) => j.status === "queued" || j.status === "running");
  const hasWindows = windowsList(v?.windows).length > 0;
  const features = useFeatures();
  const hasConflicts = !!conflicts.data?.some((f) => f.severity !== "info");
  const visible = (id: CardId) =>
    !hidden.has(id) &&
    // Phase 25: the cards of the Web leave with it.
    ((id !== "sites" && id !== "dns") || features.on("web")) &&
    (id !== "downloads" || queued) &&
    (id !== "windows" || hasWindows) &&
    (id !== "conflicts" || hasConflicts);

  const more: MenuItem[] = [
    ...(v?.installed.mailpit
      ? [{ label: t("dashboard.quick.mailbox"), glyph: G.mail, onSelect: () => run.mutate(openMailbox) }]
      : []),
    {
      label: t("dashboard.quick.scan"),
      glyph: G.broom,
      onSelect: () =>
        run.mutate(async () => {
          await startCleanScan();
          await qc.invalidateQueries({ queryKey: ["jobs"] });
        }),
    },
    { label: t("dashboard.quick.doctor"), glyph: G.health, onSelect: () => onOpen("doctor") },
    { label: t("dashboard.edit.start"), glyph: G.sliders, onSelect: () => setCustomizing(true) },
  ];
  const servicesMenu: MenuItem[] = anyInstalled
    ? [
        { label: t("dashboard.services.startAll"), glyph: G.play, disabled: all.isPending, onSelect: () => all.mutate(startAllServices) },
        { label: t("dashboard.services.stopAll"), glyph: G.power, disabled: all.isPending || !anyActive, onSelect: () => all.mutate(stopAllServices) },
      ]
    : [];

  return (
    <>
      <PageHeader
        subtitle={t("dashboard.subtitle")}
        commands={
          <CommandBar
            primary={[
              { label: t("dashboard.quick.newProject"), glyph: G.add, accent: true, onClick: () => onOpen("new-project") },
              ...(php
                ? [
                    {
                      label: t("dashboard.quick.terminal"),
                      glyph: G.terminal,
                      title: t("dashboard.quick.terminalTitle"),
                      onClick: () => run.mutate(() => openTerminal(php)),
                    },
                  ]
                : []),
            ]}
            more={more}
          />
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {run.isError && <InfoBar status="error" title={t("dashboard.quick.failed")} detail={String(run.error)} />}
        {all.isSuccess && Array.isArray(all.data) && all.data.length > 0 && (
          <InfoBar status="error" title={t("dashboard.services.notAllStarted")} detail={(all.data as string[]).join("\n")} />
        )}
        {save.isError && <InfoBar status="error" title={t("dashboard.edit.failed")} detail={String(save.error)} />}
        <UpdateBar />
        <StatusCard all={all} onOpen={onOpen} />
        <div className="@container">
          <div className="grid grid-cols-1 items-start gap-x-6 @3xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
            <div className="flex min-w-0 flex-col">
              {LEFT.filter(visible).map((id) => (
                <Panel key={id} id={id} onOpen={onOpen} menu={id === "services" ? servicesMenu : undefined}>
                  {body(id, onOpen)}
                </Panel>
              ))}
            </div>
            <div className="flex min-w-0 flex-col">
              {RIGHT.filter(visible).map((id) => (
                <Panel key={id} id={id} onOpen={onOpen}>
                  {body(id, onOpen)}
                </Panel>
              ))}
            </div>
          </div>
        </div>
      </div>
      <CustomizeDialog
        open={customizing}
        onOpenChange={setCustomizing}
        hidden={hidden}
        busy={save.isPending}
        onToggle={toggle}
        onReset={() => save.mutate({ order: [], hidden: [] })}
      />
    </>
  );
}
