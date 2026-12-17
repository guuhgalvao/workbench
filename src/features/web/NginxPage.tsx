// Nginx screen (phase 9): the service and the PHP groups of the sites, the
// generated configuration (test, apply and reload) and the versions. The
// DNS, HTTPS and the hosts file are on the Domínios e HTTPS screen
// (DomainsPage, phase 10).
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { getState } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { openNginxFile, testNginx, webReload } from "./api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { InfoBar, PageHeader, SettingsCard, SettingsGroup } from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { AvailableTool, ToolPending, ToolVersions, useCatalog, versionsTitle } from "../../components/ToolParts";
import { ServiceCard, useServices } from "../../components/ServiceCard";
import { useWeb } from "./SitesPage";

export function NginxPage() {
  const t = useT();
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const web = useWeb();
  const svc = useServices();
  const catalog = useCatalog("nginx");
  const jobs = useJobs().filter((j) => j.tool === "nginx");
  const refresh = () => {
    qc.invalidateQueries({ queryKey: ["web"] });
    qc.invalidateQueries({ queryKey: ["services"] });
    qc.invalidateQueries({ queryKey: ["doctor"] });
  };
  const act = useMutation({ mutationFn: (f: () => Promise<unknown>) => f(), onSettled: refresh });
  const test = useMutation({ mutationFn: testNginx });

  if (state.isPending || web.isPending) return <ToolPending />;
  if (state.isError || web.isError) return <ToolPending error={state.error ?? web.error} />;
  const s = state.data;
  const w = web.data;
  const installed = s.nginx.versions.length > 0;
  const nginx = svc.data?.services.find((x) => x.key === "nginx");
  const groups = svc.data?.services.filter((x) => x.key.startsWith("php-")) ?? [];
  const running = nginx?.state === "running";
  const done =
    act.isSuccess && act.data && typeof act.data === "object" && "lines" in (act.data as object)
      ? (act.data as { lines: string[] }).lines
      : null;

  return (
    <>
      <PageHeader
        subtitle={
          s.nginx.active ? (
            <>
              Nginx {s.nginx.active}
              <span className="text-fg-3">
                {" "}
                ·{" "}
                {t("web.nginx.listen", {
                  http: w.web.httpPort,
                  https: w.web.httpsPort,
                  sites: t("web.nginx.sites", { count: w.sites.length }),
                })}
              </span>
            </>
          ) : (
            t("web.nginx.intro")
          )
        }
        commands={
          installed && (
            <CommandBar
              primary={[
                {
                  label: t("web.nginx.apply"),
                  glyph: G.refresh,
                  accent: true,
                  disabled: act.isPending,
                  onClick: () => act.mutate(webReload),
                },
                {
                  label: test.isPending ? t("web.nginx.testing") : t("web.nginx.test"),
                  glyph: G.check,
                  disabled: test.isPending,
                  onClick: () => test.mutate(),
                },
              ]}
            />
          )
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {act.isError && <InfoBar status="error" title={t("web.failed")} detail={String(act.error)} />}
        {done && (
          <InfoBar status="ok" title={t("web.done")}>
            {done.join(" ")}
          </InfoBar>
        )}
        {test.data && (
          <InfoBar
            status={!test.data.tested ? "info" : test.data.ok ? "ok" : "error"}
            title={
              !test.data.tested
                ? t("web.nginx.notInstalled")
                : test.data.ok
                  ? t("web.nginx.testOk")
                  : t("web.nginx.testFailed")
            }
            detail={test.data.output}
          />
        )}

        {installed && nginx && (
          <SettingsGroup>
            <ServiceCard s={nginx} autostart={!!svc.data?.autostart.nginx} />
            {groups.map((g) => (
              <div key={g.key} className="ms-9">
                <ServiceCard s={g} autostart={false} />
              </div>
            ))}
            {running && groups.length === 0 && (
              <SettingsCard className="ms-9" title={t("web.nginx.noGroups")} description={t("web.nginx.noPhp")} />
            )}
          </SettingsGroup>
        )}

        <SettingsGroup title={t("web.nginx.config.title")}>
          <SettingsCard
            icon={<FluentIcon glyph={G.file} size={20} />}
            title={t("web.nginx.config.generated")}
            description={
              <>
                <span className="selectable text-mono">{w.confDir}</span> ·{" "}
                {w.configChanges
                  ? t("web.nginx.config.changes", { count: w.configChanges })
                  : t("web.nginx.config.upToDate")}
              </>
            }
          >
            {w.configChanges > 0 && <StatusIcon status="info" />}
            <Button onClick={() => act.mutate(() => openNginxFile("conf"))}>
              {t("web.nginx.config.open", { file: "nginx.conf" })}
            </Button>
          </SettingsCard>
          <SettingsCard
            icon={<FluentIcon glyph={G.file} size={20} />}
            title={t("web.nginx.config.logs")}
            description={<span className="selectable text-mono">{w.logsDir}</span>}
          >
            <Button onClick={() => act.mutate(() => openNginxFile("error"))}>error.log</Button>
            <Button onClick={() => act.mutate(() => openNginxFile("access"))}>access.log</Button>
          </SettingsCard>
          <SettingsCard
            icon={<FluentIcon glyph={G.code} size={20} />}
            title={t("web.nginx.config.groups")}
            description={t("web.nginx.config.groupsText", {
              children: w.web.phpChildren,
              requests: w.web.phpMaxRequests,
              base: w.web.phpPortBase,
              example: w.web.phpPortBase + 84,
            })}
          />
        </SettingsGroup>

        <ToolVersions tool="nginx" title={versionsTitle("nginx")} snap={s.nginx} catalog={catalog.catalog.data} />

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="nginx"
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
