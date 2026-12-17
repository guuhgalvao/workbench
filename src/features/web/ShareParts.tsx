// "Compartilhar" (phase 13): a site on a public URL through a Cloudflare
// Quick Tunnel. One click shares (the link is copied); the tunnel ends when
// sharing stops, when Nginx stops or when the Workbench exits. The first
// share offers to install cloudflared (one download, confirmed).
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { copyText, getState, getToolCatalog, installToolVersion } from "../../lib/api";
import { onServicesChanged } from "../dashboard/api";
import {
  getShares,
  openShare,
  type ShareStatus,
  type ShareWarning,
  startShare,
  stopShare,
} from "./api";
import { formatTime } from "../../lib/format";
import { getT, useT } from "../../lib/i18n";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Expander, ExpanderRow, InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { Confirm } from "../../components/VersionDialogs";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { AvailableTool, ToolVersions, useCatalog } from "../../components/ToolParts";

/** The shared sites, kept current by `services-changed` (the URL arrives
 * in the log of the tunnel). */
export function useShares() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = onServicesChanged(() => qc.invalidateQueries({ queryKey: ["shares"] }));
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return useQuery({ queryKey: ["shares"], queryFn: getShares, refetchInterval: 10_000 });
}

export function warningText(w: ShareWarning): string {
  const t = getT();
  switch (w) {
    case "app-debug":
      return t("web.share.warning.appDebug");
    case "root-url":
      return t("web.share.warning.rootUrl");
    case "vite-hot":
      return t("web.share.warning.viteHot");
    case "wordpress-home":
      return t("web.share.warning.wordpressHome");
  }
}

function stateOf(s: ShareStatus): { text: string; status: "ok" | "warning" | "error" | "info" } {
  const t = getT();
  const v = s.service;
  if (v.state === "running" && v.found) return { text: t("web.share.state.live"), status: "ok" };
  if (v.state === "starting") return { text: t("web.share.state.connecting"), status: "info" };
  if (v.state === "failed") return { text: t("web.share.state.failed", { message: v.message }), status: "error" };
  if (v.state === "stopped") return { text: t("web.share.state.stopped"), status: "warning" };
  return { text: v.state, status: "info" };
}

/** Shares a site; installs cloudflared first when it is missing. */
export function useShareAction() {
  const t = useT();
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const jobs = useJobs().filter((j) => j.tool === "cloudflared");
  const [asking, setAsking] = useState<string | null>(null);
  const [waiting, setWaiting] = useState<string | null>(null);
  const installed = (state.data?.cloudflared.versions.length ?? 0) > 0;
  const share = useMutation({
    mutationFn: ({ site, mail }: { site: string; mail: string[] }) => startShare(site, mail),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["shares"] });
      qc.invalidateQueries({ queryKey: ["services"] });
    },
  });
  const stop = useMutation({
    mutationFn: stopShare,
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["shares"] });
      qc.invalidateQueries({ queryKey: ["services"] });
    },
  });
  const install = useMutation({
    mutationFn: async () => {
      await getToolCatalog("cloudflared", false);
      return installToolVersion("cloudflared", "latest");
    },
  });
  // The download ended: the site that asked is shared.
  const job = install.data ? jobs.find((j) => j.id === install.data.id) : undefined;
  useEffect(() => {
    if (!waiting || !job) return;
    if (job.status === "done") {
      const site = waiting;
      setWaiting(null);
      qc.invalidateQueries({ queryKey: ["state"] });
      share.mutate({ site, mail: [] });
    } else if (job.status === "failed" || job.status === "cancelled") {
      setWaiting(null);
    }
  }, [job, waiting, qc, share]);
  const start = (site: string, mail: string[] = []) => {
    if (!installed) {
      setAsking(site);
      return;
    }
    share.mutate({ site, mail });
  };
  const dialog = (
    <Confirm
      open={asking !== null}
      onClose={() => setAsking(null)}
      title={t("web.share.install.title")}
      description={t("web.share.install.description")}
      confirm={t("web.share.install.confirm")}
      canConfirm
      busy={install.isPending}
      done={false}
      onConfirm={() => {
        const site = asking;
        setAsking(null);
        setWaiting(site);
        install.mutate();
      }}
    >
      <p className="text-body text-fg-2">{t("web.share.install.where")}</p>
    </Confirm>
  );
  const busySite = share.isPending ? share.variables?.site : waiting;
  const error = share.error ?? install.error ?? (job?.status === "failed" ? job.message : null);
  return { start, stop, share, busySite, dialog, error, installing: waiting !== null };
}

/** "Compartilhados agora": only when a site is shared. */
export function SharedNow({
  shares,
  onStop,
  stopping,
}: {
  shares: ShareStatus[];
  onStop: (site: string) => void;
  stopping?: string;
}) {
  const t = useT();
  const [copied, setCopied] = useState<string | null>(null);
  if (shares.length === 0) return null;
  const copy = async (url: string) => {
    await copyText(url);
    setCopied(url);
    setTimeout(() => setCopied(null), 1500);
  };
  return (
    <SettingsGroup title={t("web.share.now")}>
      {shares.map((s) => {
        const st = stateOf(s);
        const url = s.service.found;
        return (
          <div key={s.site} className="flex flex-col gap-1">
            <SettingsCard
              icon={<FluentIcon glyph={G.share} size={20} />}
              title={
                <span className="flex items-center gap-2">
                  {s.site}
                  <StatusIcon status={st.status} size={12} />
                  <span className="text-caption text-fg-3">{st.text}</span>
                </span>
              }
              description={
                url ? (
                  <span className="selectable text-mono">{url}</span>
                ) : (
                  t("web.share.waitingLink")
                )
              }
            >
              {url && (
                <>
                  <Button onClick={() => copy(url)}>
                    <FluentIcon glyph={G.copy} />
                    {copied === url ? t("common.actions.copied") : t("common.actions.copy")}
                  </Button>
                  <Button
                    title={t("web.share.openBrowser")}
                    aria-label={t("web.share.openBrowser")}
                    onClick={() => openShare(s.site)}
                  >
                    <FluentIcon glyph={G.globe} />
                  </Button>
                </>
              )}
              <Button disabled={stopping === s.site} onClick={() => onStop(s.site)}>
                <FluentIcon glyph={G.dismiss} />
                {stopping === s.site ? t("common.service.state.stopping") : t("common.service.stop")}
              </Button>
            </SettingsCard>
            {(s.warnings.length > 0 || (s.allowedMail?.length ?? 0) > 0) && (
              <div className="px-1">
                <InfoBar status={s.warnings.length ? "warning" : "info"} title={t("web.share.attention")}>
                  {[
                    ...s.warnings.map(warningText),
                    ...((s.allowedMail?.length ?? 0) > 0
                      ? [t("web.share.pinOnly", { list: s.allowedMail?.join(", ") ?? "" })]
                      : []),
                  ].join(" ")}
                </InfoBar>
              </div>
            )}
          </div>
        );
      })}
    </SettingsGroup>
  );
}

/** The row of a site: share with a PIN by e-mail, or stop. */
export function ShareRow({
  site,
  shared,
  running,
  onShare,
  onStop,
}: {
  site: string;
  shared?: ShareStatus;
  running: boolean;
  onShare: (mail: string[]) => void;
  onStop: () => void;
}) {
  const t = useT();
  const [mail, setMail] = useState("");
  const list = mail
    .split(/[,;\s]+/)
    .map((x) => x.trim())
    .filter(Boolean);
  const ok = list.every((m) => /^(\*|[^@\s]+)@[^@\s]+\.[^@\s]+$/.test(m));
  return (
    <ExpanderRow
      title={t("web.share.title")}
      description={
        shared
          ? t("web.share.since", { time: formatTime(shared.since), port: shared.port })
          : t("web.share.rowDescription")
      }
    >
      {shared ? (
        <Button onClick={onStop}>
          <FluentIcon glyph={G.dismiss} />
          {t("common.service.stop")}
        </Button>
      ) : (
        <>
          <input
            className="textbox w-56"
            placeholder={t("web.share.mailPlaceholder")}
            aria-label={t("web.share.mailPlaceholder")}
            value={mail}
            spellCheck={false}
            onChange={(e) => setMail(e.target.value)}
          />
          <Button disabled={!running || !ok} title={running ? site : t("web.share.startNginx")} onClick={() => onShare(list)}>
            <FluentIcon glyph={G.share} />
            {t("web.share.title")}
          </Button>
        </>
      )}
    </ExpanderRow>
  );
}

/** The versions of cloudflared, at the end of the Sites screen. */
export function TunnelExpander() {
  const t = useT();
  const [open, setOpen] = useState(false);
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const catalog = useCatalog("cloudflared");
  const jobs = useJobs().filter((j) => j.tool === "cloudflared");
  const s = state.data;
  if (!s) return null;
  const active = s.cloudflared.versions[0]?.version;
  return (
    <SettingsGroup title={t("web.share.title")}>
      <Expander
        open={open}
        onOpenChange={setOpen}
        icon={<FluentIcon glyph={G.share} size={20} />}
        title={t("web.share.tunnel.title")}
        description={
          active ? `cloudflared ${active} · ${t("web.share.tunnel.about")}` : t("web.share.tunnel.missing")
        }
      >
        <div className="flex flex-col gap-1 p-3">
          <InfoBar status="info" title={t("web.share.tunnel.limitsTitle")}>
            {t("web.share.tunnel.limits")}
          </InfoBar>
          <ToolVersions tool="cloudflared" title={t("web.share.tunnel.versions")} snap={s.cloudflared} catalog={catalog.catalog.data} />
          <JobsGroup jobs={jobs} />
          <SettingsGroup title={t("versions.available.title")}>
            <AvailableTool
              tool="cloudflared"
              catalog={catalog.catalog.data}
              loading={catalog.catalog.isPending}
              refreshing={catalog.refresh.isPending}
              onRefresh={() => catalog.refresh.mutate()}
              jobs={jobs}
            />
          </SettingsGroup>
        </div>
      </Expander>
    </SettingsGroup>
  );
}
