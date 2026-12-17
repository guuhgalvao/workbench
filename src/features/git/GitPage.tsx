// Git screen (phase 18), under Projetos in the navigation pane: the Git of
// Workbench (the PortableGit of Git for Windows, one version in bin\git), its
// update, where it stands in this PC (the PATH and the Git of the system), and
// the user's Git: identity, defaults, credentials, SSH keys, signing and the
// global ignore file. Every file of the user is written only after the diff.
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";

import { getState } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { FluentIcon, G } from "../../components/FluentIcon";
import { InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { JobsGroup, useJobs } from "../../components/Downloads";
import {
  AvailableTool,
  ToolHeader,
  ToolIntegration,
  ToolPending,
  ToolVersions,
  useCatalog,
  versionsTitle,
} from "../../components/ToolParts";
import { Button } from "../../components/ui/button";
import { getGitUser, planGitRepair } from "./api";
import { GitConfigGroups } from "./GitConfigParts";
import { GitPlanDialog, type PlanRequest } from "./GitPlanDialog";
import { IgnoreGroup, SshGroup } from "./GitSshParts";

export function GitPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const git = useCatalog("git");
  const jobs = useJobs().filter((j) => j.tool === "git");
  const installed = (state.data?.git.versions.length ?? 0) > 0;
  const user = useQuery({ queryKey: ["git-user"], queryFn: getGitUser, enabled: installed, staleTime: 5_000 });
  const [req, setReq] = useState<PlanRequest | null>(null);
  const ask = (r: Omit<PlanRequest, "id">) => setReq({ ...r, id: Date.now() });

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  const catalog = git.catalog.data;
  const u = user.data;
  const email = u?.config?.keys.find((k) => k.key === "user.email")?.effective ?? null;
  return (
    <>
      <ToolHeader tool="git" snap={s.git} />
      <div className="flex flex-col gap-1 pb-10">
        {!installed && <InfoBar status="info" title={t("git.none.title")} detail={t("git.none.text")} />}
        {git.refresh.isError && (
          <InfoBar status="error" title={t("git.update.failed")} detail={String(git.refresh.error)} />
        )}

        <ToolVersions tool="git" title={versionsTitle("git")} snap={s.git} catalog={git.catalog.data}>
          {installed && (
            <SettingsCard
              icon={<FluentIcon glyph={G.sync} size={20} />}
              title={t("git.update.title")}
              description={
                (catalog?.updates.length ?? 0) > 0
                  ? t("git.update.available", { version: catalog?.updates[0]?.version ?? "" })
                  : t("git.update.upToDate")
              }
            >
              <Button onClick={() => git.refresh.mutate()} disabled={git.refresh.isPending}>
                {t("git.update.check")}
              </Button>
            </SettingsCard>
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        {!installed && (
          <SettingsGroup title={t("versions.available.title")}>
            <AvailableTool
              tool="git"
              catalog={catalog}
              loading={git.catalog.isPending}
              refreshing={git.refresh.isPending}
              onRefresh={() => git.refresh.mutate()}
              jobs={jobs}
            />
          </SettingsGroup>
        )}

        {installed && u?.testProfile && <InfoBar status="info" title={t("git.testProfile")} />}
        {installed && u?.systemConfigMissing && (
          <InfoBar
            status="warning"
            title={t("git.settings.missing")}
            action={
              <Button onClick={() => ask({ title: t("git.settings.title"), plan: planGitRepair })}>
                {t("git.settings.review")}
              </Button>
            }
          >
            {t("git.settings.missingHint")}
          </InfoBar>
        )}
        {installed && user.isError && (
          <InfoBar status="error" title={t("git.user.failed")} detail={String(user.error)} />
        )}
        {installed && u?.config && <GitConfigGroups v={u.config} keys={u.keys} ask={ask} />}
        {installed && u && <SshGroup u={u} email={email} ask={ask} />}
        {installed && u && <IgnoreGroup u={u} ask={ask} />}

        <ToolIntegration
          items={s.integration.items.filter((x) => /[\/]git[\/]/i.test(x.name))}
          ok={t("git.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
      <GitPlanDialog req={req} onClose={() => setReq(null)} />
    </>
  );
}
