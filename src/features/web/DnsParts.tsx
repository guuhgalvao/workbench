// The DNS of the local domains (phase 10): part of the tray, answering only
// *.test and *.localhost on a loopback address, and the Windows rule (NRPT)
// that sends those names to it. On the Domínios e HTTPS screen (one
// expander, plus the rule command while it is missing) and on the Painel
// (one card).
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  type DnsOwner,
  type DnsView,
  getDns,
  onDnsChanged,
  setDnsEnabled,
  testDnsName,
} from "./api";
import { getT, useT } from "../../lib/i18n";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Expander, ExpanderRow, InfoBar, LoadingState, SettingsCard, SettingsGroup } from "../../components/Settings";
import { StatusIcon, type Status } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { AdminButton } from "../doctor/AdminDialog";

/** The DNS, refreshed by `dns-changed` and every few seconds. */
export function useDns() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = onDnsChanged(() => qc.invalidateQueries({ queryKey: ["dns"] }));
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return useQuery({ queryKey: ["dns"], queryFn: getDns, refetchInterval: 10000 });
}

const wildcard = (o: DnsOwner) => o.addr.startsWith("0.0.0.0:") || o.addr.startsWith("[::]:");

function ownerText(o: DnsOwner): string {
  const t = getT();
  const svc = o.services.length ? ` (${t("web.dns.service", { list: o.services.join(", ") })})` : "";
  return `${o.proto.toUpperCase()} ${o.addr}: ${o.name}, PID ${o.pid}${svc}${o.exe ? ` · ${o.exe}` : ""}`;
}

const ruleOk = (d: DnsView) => {
  const r = d.status.nrpt;
  return !!r && r.portOk && r.zones.every((z) => z.ok);
};

/** The DNS answers the local names for Windows: then the hosts file is only
 * a reserve. */
export function dnsServes(d: DnsView | undefined): boolean {
  return !!d && d.state === "running" && d.status.responding && (!d.realRoot || ruleOk(d));
}

/** What the tray's DNS is doing, in a few words and a status. */
export function dnsSummary(d: DnsView): { title: string; status: Status; detail: string } {
  const t = getT();
  const addr = d.status.address.replace(/:53$/, "");
  if (d.state === "off") {
    return { title: t("web.dns.off"), status: "info", detail: t("web.dns.offDetail") };
  }
  if (d.state === "failed") {
    return { title: t("web.dns.failed"), status: "error", detail: d.message };
  }
  if (d.realRoot && d.status.nrpt && !ruleOk(d)) {
    return {
      title: t("web.dns.noRule", { addr }),
      status: "warning",
      detail: t("web.dns.noRuleDetail"),
    };
  }
  return {
    title: t("web.dns.answering", { addr }),
    status: d.status.responding ? "ok" : "warning",
    detail: t("web.dns.answeringDetail"),
  };
}

function useToggle() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (on: boolean) => setDnsEnabled(on),
    onSuccess: (v) => qc.setQueryData(["dns"], v),
    onSettled: () => qc.invalidateQueries({ queryKey: ["doctor"] }),
  });
}

/** The card of the Painel. */
export function DnsCard({ onOpen }: { onOpen: () => void }) {
  const t = useT();
  const q = useDns();
  const toggle = useToggle();
  if (!q.data) return null;
  const d = q.data;
  const s = dnsSummary(d);
  return (
    <SettingsCard
      icon={<FluentIcon glyph={G.globe} size={20} />}
      title={t("web.dns.cardTitle", { summary: s.title })}
      description={s.detail}
    >
      <StatusIcon status={s.status} />
      <Button disabled={toggle.isPending} onClick={() => toggle.mutate(d.state === "off")}>
        {d.state === "off" ? t("web.dns.turnOn") : t("web.dns.turnOff")}
      </Button>
      <Button onClick={onOpen}>{t("common.actions.details")}</Button>
    </SettingsCard>
  );
}

/** The DNS group of the Domínios e HTTPS screen: one expander with the
 * details, and the command of the rule only while the rule is missing. */
export function DnsGroup() {
  const t = useT();
  const q = useDns();
  const toggle = useToggle();
  const [copied, setCopied] = useState(false);
  const [name, setName] = useState("");
  const test = useMutation({ mutationFn: testDnsName });

  if (q.isPending)
    return (
      <SettingsGroup title="DNS">
        <LoadingState cards={1} />
      </SettingsGroup>
    );
  if (q.isError)
    return (
      <SettingsGroup title="DNS">
        <InfoBar status="error" title={t("web.dns.readFailed")} detail={String(q.error)} />
      </SettingsGroup>
    );
  const d = q.data;
  const s = dnsSummary(d);
  const rule = d.status.nrpt;
  const ok = ruleOk(d);
  const others = d.status.owners.filter((o) => o.pid !== d.ownPid);
  const blocking = others.filter((o) => !wildcard(o));

  return (
    <SettingsGroup title="DNS">
      {toggle.isError && <InfoBar status="error" title={t("web.failed")} detail={String(toggle.error)} />}
      {blocking.length > 0 && (
        <InfoBar status="error" title={t("web.dns.blocked", { addr: d.status.address })}>
          {blocking.map(ownerText).join(" · ")}
        </InfoBar>
      )}
      <Expander
        icon={<FluentIcon glyph={G.globe} size={20} />}
        title={s.title}
        description={s.detail}
        actions={
          <>
            <StatusIcon status={s.status} />
            <Button
              variant={d.state === "off" ? "accent" : undefined}
              disabled={toggle.isPending}
              onClick={() => toggle.mutate(d.state === "off")}
            >
              {d.state === "off" ? t("web.dns.turnOn") : t("web.dns.turnOff")}
            </Button>
          </>
        }
      >
        <ExpanderRow
          title={t("web.dns.address", { addr: d.status.address })}
          description={
            others.length
              ? others.every(wildcard)
                ? t("web.dns.alsoHarmless", { list: others.map(ownerText).join(" · ") })
                : t("web.dns.also", { list: others.map(ownerText).join(" · ") })
              : t("web.dns.loopback")
          }
        />
        {d.realRoot && rule && (
          <ExpanderRow
            title={t("web.dns.rule")}
            description={[
              rule.zones
                .map((z) => `${z.namespace} → ${z.servers.length ? z.servers.join(", ") : t("web.dns.noZoneRule")}`)
                .join(" · "),
              rule.policy ? t("web.dns.policy") : null,
              !rule.portOk ? t("web.dns.port53") : null,
            ]
              .filter(Boolean)
              .join(" · ")}
          >
            <StatusIcon status={ok ? "ok" : "warning"} />
          </ExpanderRow>
        )}
        {d.status.windows.length > 0 && (
          <ExpanderRow
            title={t("web.dns.windows")}
            description={d.status.windows.map((p) => `${p.name} → ${p.error ?? p.addrs.join(", ")}`).join(" · ")}
          >
            <StatusIcon status={d.status.windows.every((p) => p.ok) ? "ok" : "warning"} />
          </ExpanderRow>
        )}
        <ExpanderRow
          title={t("web.dns.testName")}
          description={
            test.data ? (
              <span className="selectable">
                Workbench: {test.data.workbench.length ? test.data.workbench.join(", ") : test.data.workbenchError}
                {" · "}Windows: {test.data.windows.error ?? test.data.windows.addrs.join(", ")}
                {!test.data.inZone && ` · ${t("web.dns.outOfZone")}`}
              </span>
            ) : test.isError ? (
              String(test.error)
            ) : (
              t("web.dns.testDescription")
            )
          }
        >
          <input
            className="textbox w-56"
            placeholder="tenant.site.test"
            aria-label={t("web.dns.testName")}
            value={name}
            spellCheck={false}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && name.trim()) test.mutate(name);
            }}
          />
          <Button disabled={!name.trim() || test.isPending} onClick={() => test.mutate(name)}>
            {test.isPending ? t("web.nginx.testing") : t("web.dns.test")}
          </Button>
        </ExpanderRow>
      </Expander>
      {d.realRoot && rule && !ok && (
        <SettingsCard
          icon={<FluentIcon glyph={G.terminal} size={20} />}
          title={t("web.dns.createRule")}
          description={<span className="selectable text-mono break-all">{d.status.command}</span>}
        >
          <div className="flex shrink-0 gap-2">
            <AdminButton request={{ action: "dns-rule" }} variant="accent" />
            <Button
              onClick={() => {
                navigator.clipboard?.writeText(d.status.command).then(() => setCopied(true));
              }}
            >
              <FluentIcon glyph={G.copy} />
              {copied ? t("common.actions.copied") : t("common.actions.copy")}
            </Button>
          </div>
        </SettingsCard>
      )}
    </SettingsGroup>
  );
}
