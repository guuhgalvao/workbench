// A service of the tray (phase 8): its state, actions, ports, log and "Iniciar
// com o Workbench". Used by the Painel and by the screens of each service.
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  getServiceLog,
  getServices,
  onServicesChanged,
  openServiceLog,
  restartService,
  type ServiceStatus,
  setServiceAutostart,
  startService,
  stopService,
} from "../features/dashboard/api";
import { getT, useT } from "../lib/i18n";
import { FluentIcon, G } from "./FluentIcon";
import { Expander, ExpanderRow, InfoBar } from "./Settings";
import { MoreMenu } from "./settings/MoreMenu";
import { StatusIcon, type Status } from "./StatusIcon";
import { Button } from "./ui/button";
import { Switch } from "./ui/switch";

/** The services, refreshed by `services-changed` and every few seconds. */
export function useServices() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = onServicesChanged(() => {
      qc.invalidateQueries({ queryKey: ["services"] });
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["mysql-info"] });
    });
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return useQuery({ queryKey: ["services"], queryFn: getServices, refetchInterval: 4000 });
}

export function stateText(s: ServiceStatus): string {
  const t = getT();
  switch (s.state) {
    case "stopped":
      return t("common.service.state.stopped");
    case "starting":
      return t("common.service.state.starting");
    case "running":
      return s.conflicts.length ? t("common.service.state.runningConflict") : t("common.service.state.running");
    case "stopping":
      return t("common.service.state.stopping");
    case "restarting":
      return t("common.service.state.restarting", { attempt: s.attempt, of: s.of });
    case "failed":
      return t("common.service.state.failed");
  }
}

export function stateStatus(s: ServiceStatus): Status {
  if (s.state === "failed") return "error";
  if (s.state === "running") return s.conflicts.length ? "warning" : "ok";
  if (s.state === "stopped") return "info";
  return "warning";
}

export function uptime(secs: number) {
  const t = getT();
  if (secs < 60) return t("common.service.seconds", { s: secs });
  if (secs < 3600) return t("common.service.minutes", { m: Math.floor(secs / 60) });
  return t("common.service.hours", { h: Math.floor(secs / 3600), m: Math.floor((secs % 3600) / 60) });
}

const glyphOf = (key: string) =>
  key === "mysql"
    ? G.server
    : key === "mailpit"
      ? G.mail
      : key === "nginx"
        ? G.network
        : key.startsWith("php-")
          ? G.code
          : G.power;

function LogView({ k }: { k: string }) {
  const t = useT();
  const log = useQuery({
    queryKey: ["service-log", k],
    queryFn: () => getServiceLog(k, 60),
    refetchInterval: 2000,
  });
  const lines = log.data ?? [];
  return (
    <pre className="selectable scroll max-h-64 overflow-auto rounded-control border border-card-stroke bg-layer p-3 text-mono text-caption whitespace-pre-wrap">
      {lines.length ? lines.join("\n") : t("common.service.noLog")}
    </pre>
  );
}

/** A service: state, actions, ports, log and "Iniciar com o Workbench". */
export function ServiceCard({
  s,
  autostart,
  installed = true,
  defaultOpen,
}: {
  s: ServiceStatus;
  autostart: boolean;
  installed?: boolean;
  defaultOpen?: boolean;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [open, setOpen] = useState(!!defaultOpen);
  const act = useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["services"] });
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["mysql-info"] });
    },
  });
  const auto = useMutation({
    mutationFn: (on: boolean) => setServiceAutostart(s.key, on),
    onSettled: () => qc.invalidateQueries({ queryKey: ["services"] }),
  });
  const active = s.state !== "stopped" && s.state !== "failed";
  const details = [
    stateText(s),
    s.pid ? `PID ${s.pid}` : null,
    s.ports.length ? t("common.service.ports", { count: s.ports.length, list: s.ports.join(", ") }) : null,
    s.uptimeSecs != null && s.state === "running" ? t("common.service.since", { time: uptime(s.uptimeSecs) }) : null,
  ].filter(Boolean);
  return (
    <Expander
      open={open}
      onOpenChange={setOpen}
      icon={<FluentIcon glyph={glyphOf(s.key)} size={20} />}
      title={
        <span className="flex items-center gap-2">
          {s.label}
          <StatusIcon status={stateStatus(s)} size={12} />
        </span>
      }
      description={installed ? details.join(" · ") : t("common.service.notInstalled")}
      actions={
        installed && (
          <>
            {active ? (
              <Button
                disabled={act.isPending || s.state === "stopping"}
                onClick={() => act.mutate(() => stopService(s.key))}
              >
                <FluentIcon glyph={G.power} />
                {t("common.service.stop")}
              </Button>
            ) : (
              <Button variant="accent" disabled={act.isPending} onClick={() => act.mutate(() => startService(s.key))}>
                {act.isPending ? t("common.service.starting") : t("common.service.start")}
              </Button>
            )}
            <MoreMenu
              items={[
                ...(active
                  ? [
                      {
                        label: t("common.service.restart"),
                        glyph: G.refresh,
                        disabled: act.isPending || s.state !== "running",
                        onSelect: () => act.mutate(() => restartService(s.key)),
                      },
                    ]
                  : []),
                { label: t("common.service.openLog"), glyph: G.file, onSelect: () => act.mutate(() => openServiceLog(s.key)) },
              ]}
            />
          </>
        )
      }
    >
      <div>
        {act.isError && (
          <div className="px-4 pt-3">
            <InfoBar status="error" title={t("common.service.failedAction")} detail={String(act.error)} />
          </div>
        )}
        {s.state === "failed" && (
          <div className="px-4 pt-3">
            <InfoBar status="error" title={t("common.service.failed")} detail={s.message} />
          </div>
        )}
        {s.conflicts.map((c) => (
          <div key={`${c.pid}-${c.addr}`} className="px-4 pt-3">
            <InfoBar status="warning" title={t("common.service.conflictTitle", { port: c.port })}>
              {c.exe
                ? t("common.service.conflictExe", { name: c.name, pid: c.pid, exe: c.exe, addr: c.addr })
                : t("common.service.conflict", { name: c.name, pid: c.pid, addr: c.addr })}
            </InfoBar>
          </div>
        ))}
        <ExpanderRow
          title={t("common.service.autostart")}
          description={t("common.service.autostartDescription")}
        >
          <span className="text-body text-fg-2">{autostart ? t("common.on") : t("common.off")}</span>
          <Switch
            aria-label={t("common.service.autostart")}
            checked={autostart}
            disabled={auto.isPending || !installed}
            onCheckedChange={(v) => auto.mutate(v)}
          />
        </ExpanderRow>
        <ExpanderRow
          title={t("common.service.log")}
          description={<span className="selectable text-mono break-all">{s.log}</span>}
        >
          <Button onClick={() => act.mutate(() => openServiceLog(s.key))}>
            <FluentIcon glyph={G.file} />
            {t("common.service.openLog")}
          </Button>
        </ExpanderRow>
        {open && (
          <div className="border-t border-divider py-3 pr-4 pl-[52px]">
            <LogView k={s.key} />
          </div>
        )}
        {s.restarts > 0 && (
          <ExpanderRow
            title={t("common.service.restarts")}
            description={t("common.service.restartsText", { count: s.restarts })}
          />
        )}
      </div>
    </Expander>
  );
}

