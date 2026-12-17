// Domínios e HTTPS screen (phase 10): how the local names reach this PC and
// why the browsers, PHP and Node trust them. The DNS of the tray, the CA of
// the Workbench (trust and certificates), the CA outside the browsers (PHP
// bundle, NODE_EXTRA_CA_CERTS, curl.exe) and the hosts file as a reserve.
// Each part is one expander whose header says if all is well; the details
// and the rarely used actions stay inside, and only what needs doing shows
// a button in the header.
import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";

import { sslInit, sslRenew, sslTrust, writeCaBundle } from "./api";
import { formatDate } from "../../lib/format";
import { Trans, useT } from "../../lib/i18n";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Expander, ExpanderRow, InfoBar, PageHeader, SettingsCard, SettingsGroup } from "../../components/Settings";
import { StatusIcon, type Status } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { ToolPending } from "../../components/ToolParts";
import { CODE } from "../../components/VersionDialogs";
import { useWeb } from "./SitesPage";
import { DnsGroup, dnsServes, useDns } from "./DnsParts";
import { FixDialog } from "../doctor/FixDialog";
import { AdminButton } from "../doctor/AdminDialog";

export function DomainsPage() {
  const t = useT();
  const qc = useQueryClient();
  const web = useWeb();
  const dns = useDns();
  const [copiedHosts, setCopiedHosts] = useState(false);
  const [copiedProfile, setCopiedProfile] = useState(false);
  const [integrate, setIntegrate] = useState(false);
  const refresh = () => {
    qc.invalidateQueries({ queryKey: ["web"] });
    qc.invalidateQueries({ queryKey: ["services"] });
    qc.invalidateQueries({ queryKey: ["doctor"] });
  };
  const act = useMutation({ mutationFn: (f: () => Promise<unknown>) => f(), onSettled: refresh });

  if (web.isPending) return <ToolPending />;
  if (web.isError) return <ToolPending error={web.error} />;
  const w = web.data;
  const ca = w.ssl.ca;
  const ready = ca.state === "ready";
  const certProblems = w.ssl.sites.filter((c) => c.state !== "ok");
  const done =
    act.isSuccess && act.data && typeof act.data === "object" && "lines" in (act.data as object)
      ? (act.data as { lines: string[] }).lines
      : null;

  // The CA outside the browsers.
  const o = w.caOutside;
  const phpOk = o.bundle === "ok" && o.profileUsesBundle;
  const nodeOk = o.nodeEnv !== null && o.nodeEnv.toLowerCase() === o.nodeWant.toLowerCase();
  const outsideStatus: Status = o.bundle !== "ok" || o.nodeEnv === null ? "warning" : phpOk && nodeOk ? "ok" : "info";
  const outsideTitle =
    phpOk && nodeOk
      ? t("web.domains.outside.both")
      : phpOk
        ? t("web.domains.outside.phpOnly")
        : nodeOk
          ? t("web.domains.outside.nodeOnly")
          : t("web.domains.outside.neither");

  // The hosts file: a reserve while the DNS answers.
  const serves = dnsServes(dns.data);
  const missing = w.hosts.missing.length;
  const copy = t("common.actions.copy");
  const copied = t("common.actions.copied");

  return (
    <>
      <PageHeader subtitle={t("web.domains.subtitle")} />
      <div className="flex flex-col gap-1 pb-10">
        {act.isError && <InfoBar status="error" title={t("web.failed")} detail={String(act.error)} />}
        {done && (
          <InfoBar status="ok" title={t("web.done")}>
            {done.join(" ")}
          </InfoBar>
        )}

        <DnsGroup />

        <SettingsGroup title="HTTPS">
          {!ready && (
            <SettingsCard
              icon={<FluentIcon glyph={G.lock} size={20} />}
              title={ca.state === "missing" ? t("web.domains.ca.missing") : ca.name}
              description={ca.state === "missing" ? t("web.domains.ca.missingText") : t("web.domains.ca.foreignText")}
            >
              <Button
                variant="accent"
                disabled={act.isPending}
                onClick={() => act.mutate(() => sslInit(ca.state !== "missing"))}
              >
                {ca.state === "missing" ? t("web.domains.ca.create") : t("web.domains.ca.createNew")}
              </Button>
            </SettingsCard>
          )}
          {ready && (
            <Expander
              icon={<FluentIcon glyph={G.lock} size={20} />}
              title={ca.name}
              description={[
                w.ssl.trusted ? t("web.domains.ca.trusted") : t("web.domains.ca.notTrusted"),
                certProblems.length
                  ? t("web.domains.ca.toRenew", { count: certProblems.length })
                  : t("web.domains.ca.upToDate", { count: w.ssl.sites.length }),
                t("web.domains.ca.until", { date: formatDate(`${ca.notAfter}T12:00:00`) }),
              ].join(" · ")}
              actions={
                <>
                  <StatusIcon status={!w.ssl.trusted ? "warning" : certProblems.length ? "info" : "ok"} />
                  {!w.ssl.trusted && (
                    <Button variant="accent" disabled={act.isPending} onClick={() => act.mutate(() => sslTrust(true))}>
                      {t("web.domains.ca.trust")}
                    </Button>
                  )}
                </>
              }
            >
              <ExpanderRow title={t("web.domains.ca.scope")} description={t("web.domains.ca.scopeText")} />
              <ExpanderRow
                title={w.ssl.trusted ? t("web.domains.ca.trustedTitle") : t("web.domains.ca.notTrustedTitle")}
                description={w.ssl.trusted ? t("web.domains.ca.trustedText") : t("web.domains.ca.notTrustedText")}
              >
                {w.ssl.trusted && (
                  <Button disabled={act.isPending} onClick={() => act.mutate(() => sslTrust(false))}>
                    {t("web.domains.ca.untrust")}
                  </Button>
                )}
              </ExpanderRow>
              <ExpanderRow
                title={t("web.domains.ca.certificates")}
                description={
                  certProblems.length
                    ? t("web.domains.ca.renewNext", { list: certProblems.map((c) => c.name).join(", ") })
                    : t("web.domains.ca.certificatesText")
                }
              >
                <Button disabled={act.isPending} onClick={() => act.mutate(() => sslRenew(certProblems.length === 0))}>
                  {t("web.domains.ca.renew")}
                </Button>
              </ExpanderRow>
            </Expander>
          )}
          {ready && (
            <Expander
              icon={<FluentIcon glyph={G.code} size={20} />}
              title={outsideTitle}
              description={t("web.domains.outside.description")}
              actions={
                <>
                  <StatusIcon status={outsideStatus} />
                  {o.bundle !== "ok" && (
                    <Button disabled={act.isPending} onClick={() => act.mutate(writeCaBundle)}>
                      {t("web.domains.outside.rewrite")}
                    </Button>
                  )}
                  {!nodeOk && <Button onClick={() => setIntegrate(true)}>{t("web.domains.outside.integrate")}</Button>}
                </>
              }
            >
              <ExpanderRow
                title={
                  o.bundle !== "ok"
                    ? t("web.domains.outside.bundleOld")
                    : o.profileUsesBundle
                      ? t("web.domains.outside.bundleUsed")
                      : t("web.domains.outside.bundleUnused")
                }
                description={
                  <>
                    <Trans
                      text={t("web.domains.outside.bundleText", { path: o.bundlePath })}
                      components={{ code: CODE }}
                    />
                    {!o.profileUsesBundle && (
                      <>
                        {" "}
                        <Trans
                          text={t("web.domains.outside.profileCommand", { command: o.profileCommand })}
                          components={{ code: CODE }}
                        />
                      </>
                    )}
                  </>
                }
              >
                {!o.profileUsesBundle && (
                  <Button
                    onClick={() => {
                      navigator.clipboard?.writeText(o.profileCommand).then(() => setCopiedProfile(true));
                    }}
                  >
                    <FluentIcon glyph={G.copy} />
                    {copiedProfile ? copied : copy}
                  </Button>
                )}
              </ExpanderRow>
              <ExpanderRow
                title={
                  o.nodeEnv === null
                    ? t("web.domains.outside.nodeMissing")
                    : nodeOk
                      ? t("web.domains.outside.nodeUsed")
                      : t("web.domains.outside.nodeOther")
                }
                description={
                  o.nodeEnv === null
                    ? t("web.domains.outside.nodeMissingText", { path: o.nodeWant })
                    : `NODE_EXTRA_CA_CERTS = ${o.nodeEnv}`
                }
              />
              <ExpanderRow
                title={t("web.domains.outside.curl")}
                description={<Trans text={t("web.domains.outside.curlText")} components={{ code: CODE }} />}
              />
            </Expander>
          )}
        </SettingsGroup>

        <SettingsGroup title={t("web.domains.hosts.title")}>
          <Expander
            icon={<FluentIcon glyph={G.network} size={20} />}
            title={
              serves
                ? t("web.domains.hosts.reserve")
                : missing
                  ? t("web.domains.hosts.missing", { count: missing })
                  : t("web.domains.hosts.allThere")
            }
            description={
              serves
                ? [
                    t("web.domains.hosts.reserveText"),
                    missing ? t("web.domains.hosts.outside", { count: missing }) : null,
                  ]
                    .filter(Boolean)
                    .join(" ")
                : t("web.domains.hosts.noDns")
            }
            actions={<StatusIcon status={missing ? (serves ? "info" : "warning") : "ok"} />}
          >
            <ExpanderRow
              title={
                missing
                  ? t("web.domains.hosts.missingTitle")
                  : w.hosts.block
                    ? t("web.domains.hosts.inBlock")
                    : t("web.domains.hosts.inLaragon")
              }
              description={
                missing
                  ? w.hosts.missing.slice(0, 8).join(", ") + (missing > 8 ? "…" : "")
                  : t("web.domains.hosts.names", { count: w.hosts.names.length, path: w.hosts.path })
              }
            />
            <ExpanderRow
              title={t("web.domains.hosts.update")}
              description={<span className="selectable text-mono break-all">{w.hosts.command}</span>}
            >
              <div className="flex shrink-0 gap-2">
                <AdminButton request={{ action: "hosts" }} />
                <Button
                  onClick={() => {
                    navigator.clipboard?.writeText(w.hosts.command).then(() => setCopiedHosts(true));
                  }}
                >
                  <FluentIcon glyph={G.copy} />
                  {copiedHosts ? copied : copy}
                </Button>
              </div>
            </ExpanderRow>
          </Expander>
        </SettingsGroup>

        <FixDialog fix={integrate ? "integrate" : null} onClose={() => setIntegrate(false)} />
      </div>
    </>
  );
}
