// A service of the Painel (revision 0.17.x): one compact row with the state,
// a toggle that starts and stops it and a "…" with the rest (restart, log,
// "Iniciar com o Workbench", open the screen). The long form, with the log
// inside, stays on the screen of each service (`ServiceCard`).
import { useMutation, useQueryClient } from "@tanstack/react-query";

import { useT } from "../../lib/i18n";
import { type Page, titleKey } from "../../lib/pages";
import {
  openServiceLog,
  restartService,
  type ServiceStatus,
  setServiceAutostart,
  startService,
  stopService,
} from "./api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { InfoBar } from "../../components/Settings";
import { MoreMenu, useRowMenu, type MenuItem } from "../../components/settings/MoreMenu";
import { stateStatus, stateText, uptime } from "../../components/ServiceCard";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { Switch } from "../../components/ui/switch";

const glyphOf = (key: string) =>
  key === "mysql" ? G.server : key === "mailpit" ? G.mail : key === "nginx" ? G.network : G.power;

/** The screen of each service. */
const SCREEN: Record<string, Page> = { mysql: "mysql", postgresql: "postgresql", mailpit: "mail", nginx: "nginx" };

export function ServiceRow({
  s,
  groups,
  autostart,
  installed,
  onOpen,
}: {
  s: ServiceStatus;
  /** The php-cgi groups of the Nginx, shown under it. */
  groups: ServiceStatus[];
  autostart: boolean;
  installed: boolean;
  onOpen: (page: Page) => void;
}) {
  const t = useT();
  const qc = useQueryClient();
  const menu = useRowMenu();
  const act = useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["services"] });
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["mysql-info"] });
    },
  });
  const page = SCREEN[s.key];
  const active = s.state !== "stopped" && s.state !== "failed";
  const settled = s.state === "running" || s.state === "stopped" || s.state === "failed";
  const details = [
    installed ? stateText(s) : t("common.service.notInstalled"),
    installed && s.ports.length ? t("common.service.ports", { count: s.ports.length, list: s.ports.join(", ") }) : null,
    installed && s.uptimeSecs != null && s.state === "running"
      ? t("common.service.since", { time: uptime(s.uptimeSecs) })
      : null,
  ].filter(Boolean);

  const items: MenuItem[] = [
    {
      label: t("common.service.restart"),
      glyph: G.refresh,
      disabled: s.state !== "running" || act.isPending,
      onSelect: () => act.mutate(() => restartService(s.key)),
    },
    { label: t("common.service.openLog"), glyph: G.file, onSelect: () => act.mutate(() => openServiceLog(s.key)) },
    {
      label: t("common.service.autostart"),
      glyph: G.power,
      checked: autostart,
      onSelect: () => act.mutate(() => setServiceAutostart(s.key, !autostart)),
    },
    ...(page
      ? [{ label: t("dashboard.openScreen", { page: t(titleKey(page)) }), glyph: G.chevronRight, onSelect: () => onOpen(page) }]
      : []),
  ];

  return (
    <div className="flex flex-col" onContextMenu={installed ? menu.onContextMenu : undefined}>
      <div className="flex min-h-14 items-center gap-3 px-4 py-2">
        <FluentIcon glyph={glyphOf(s.key)} size={20} className="text-fg-2" />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2 text-body">
            <span className="truncate">{s.label}</span>
            {installed && <StatusIcon status={stateStatus(s)} size={12} />}
          </div>
          <div className="truncate text-caption text-fg-2">{details.join(" · ")}</div>
        </div>
        {installed ? (
          <>
            <Switch
              aria-label={t("dashboard.services.toggle", { name: s.label })}
              checked={active}
              disabled={act.isPending || !settled}
              onCheckedChange={(on) => act.mutate(() => (on ? startService(s.key) : stopService(s.key)))}
            />
            <MoreMenu items={items} menu={menu} />
          </>
        ) : (
          page && (
            <Button onClick={() => onOpen(page)}>{t("dashboard.services.installAction")}</Button>
          )
        )}
      </div>
      {groups.length > 0 && (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 pr-4 pb-3 pl-[52px] text-caption text-fg-2">
          {groups.map((g) => (
            <span key={g.key} className="inline-flex items-center gap-1.5">
              <StatusIcon status={stateStatus(g)} size={10} />
              {g.label}
            </span>
          ))}
        </div>
      )}
      {(act.isError || s.state === "failed" || s.conflicts.length > 0) && (
        <div className="flex flex-col gap-2 px-4 pb-3">
          {act.isError && <InfoBar status="error" title={t("common.service.failedAction")} detail={String(act.error)} />}
          {s.state === "failed" && <InfoBar status="error" title={t("common.service.failed")} detail={s.message} />}
          {s.conflicts.map((c) => (
            <InfoBar key={`${c.pid}-${c.addr}`} status="warning" title={t("common.service.conflictTitle", { port: c.port })}>
              {c.exe
                ? t("common.service.conflictExe", { name: c.name, pid: c.pid, exe: c.exe, addr: c.addr })
                : t("common.service.conflict", { name: c.name, pid: c.pid, addr: c.addr })}
            </InfoBar>
          ))}
        </div>
      )}
    </div>
  );
}
