// E-mail screen (phase 8): Mailpit, the local mailbox. The service, the
// counter of new messages (from its local API), whether the PHP profile sends
// mail() to it, and the versions.
import { useMutation, useQuery } from "@tanstack/react-query";

import { getState } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { getMailCounter, getMailInfo, openMailbox } from "./api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { InfoBar, PageHeader, SettingsCard, SettingsGroup } from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { AvailableTool, ToolPending, ToolVersions, useCatalog, versionsTitle } from "../../components/ToolParts";
import { ServiceCard, useServices } from "../../components/ServiceCard";

export function MailPage({ onShowProfile }: { onShowProfile: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const info = useQuery({ queryKey: ["mail-info"], queryFn: getMailInfo });
  const svc = useServices();
  const service = svc.data?.services.find((x) => x.key === "mailpit");
  const running = service?.state === "running";
  const counter = useQuery({
    queryKey: ["mail-counter"],
    queryFn: getMailCounter,
    refetchInterval: running ? 5000 : false,
    enabled: running,
  });
  const catalog = useCatalog("mailpit");
  const jobs = useJobs().filter((j) => j.tool === "mailpit");
  const open = useMutation({ mutationFn: openMailbox });

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;
  const s = state.data;
  const m = info.data;
  const installed = s.mailpit.versions.length > 0;
  const c = counter.data;
  return (
    <>
      <PageHeader
        subtitle={
          s.mailpit.active ? (
            <>
              Mailpit {s.mailpit.active}
              {m && <span className="text-fg-3"> · {t("mail.page.where", { port: m.smtpPort, url: m.url })}</span>}
            </>
          ) : (
            t("mail.page.intro")
          )
        }
        commands={
          installed && (
            <CommandBar
              primary={[
                { label: t("mail.page.open"), glyph: G.mail, accent: true, disabled: !running, onClick: () => open.mutate() },
              ]}
            />
          )
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {open.isError && <InfoBar status="error" title={t("mail.page.openFailed")} detail={String(open.error)} />}
        {installed && service && (
          <SettingsGroup>
            <ServiceCard s={service} autostart={!!svc.data?.autostart.mailpit} />
            <SettingsCard
              icon={<FluentIcon glyph={G.mail} size={20} />}
              title={
                !running
                  ? t("mail.page.mailbox")
                  : c
                    ? t("mail.page.unread", { count: c.unread, total: c.total })
                    : t("mail.page.reading")
              }
              description={running ? t("mail.page.refresh") : t("mail.page.startToSee")}
            >
              {running && c && c.unread > 0 && (
                <span className="rounded-full bg-accent px-2 text-caption font-semibold text-on-accent">{c.unread}</span>
              )}
            </SettingsCard>
          </SettingsGroup>
        )}

        {m && (
          <SettingsGroup title={t("mail.senders.title")}>
            <SettingsCard
              icon={<FluentIcon glyph={G.code} size={20} />}
              title={t("mail.senders.php")}
              description={
                m.phpOk
                  ? t("mail.senders.phpOk", { port: m.smtpPort })
                  : t("mail.senders.phpOther", { host: m.phpHost, phpPort: m.phpPort, port: m.smtpPort })
              }
            >
              <StatusIcon status={m.phpOk ? "ok" : "warning"} />
              {!m.phpOk && <Button onClick={onShowProfile}>{t("mail.senders.fixProfile")}</Button>}
            </SettingsCard>
            <SettingsCard
              icon={<FluentIcon glyph={G.apps} size={20} />}
              title={t("mail.senders.projects")}
              description={
                <span className="selectable text-mono">
                  MAIL_MAILER=smtp · MAIL_HOST=127.0.0.1 · MAIL_PORT={m.smtpPort} ({t("mail.senders.anyLogin")})
                </span>
              }
            />
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("mail.senders.messages")}
              description={
                <span className="selectable text-mono break-all">
                  {m.data}\mailpit.db ({t("mail.senders.keep")})
                </span>
              }
            />
          </SettingsGroup>
        )}

        <ToolVersions tool="mailpit" title={versionsTitle("mailpit")} snap={s.mailpit} catalog={catalog.catalog.data} />

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="mailpit"
            catalog={catalog.catalog.data}
            loading={catalog.catalog.isPending}
            refreshing={catalog.refresh.isPending}
            onRefresh={() => catalog.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>
      </div>
    </>
  );
}
