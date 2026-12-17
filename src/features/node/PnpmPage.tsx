// pnpm screen, under Node in the navigation pane: the versions in bin\pnpm,
// its folders, its download queue, the versions available and the integration.
// pnpm does not depend on the active Node version.
import { useQuery } from "@tanstack/react-query";

import { getState, getToolPaths } from "../../lib/api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { useT } from "../../lib/i18n";
import { SettingsCard, SettingsGroup } from "../../components/Settings";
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

export function PnpmPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const paths = useQuery({ queryKey: ["tool-paths"], queryFn: getToolPaths, staleTime: Infinity });
  const pnpm = useCatalog("pnpm");
  const jobs = useJobs().filter((j) => j.tool === "pnpm");

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  return (
    <>
      <ToolHeader tool="pnpm" snap={s.pnpm} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions tool="pnpm" title={versionsTitle("pnpm")} snap={s.pnpm} catalog={pnpm.catalog.data}>
          {paths.data && (
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("node.pnpm.folders")}
              description={
                <span className="selectable text-mono break-all">
                  PNPM_HOME: {paths.data.pnpmHome} · store: {paths.data.pnpmStore} · cache: {paths.data.pnpmCache}
                </span>
              }
            />
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="pnpm"
            catalog={pnpm.catalog.data}
            loading={pnpm.catalog.isPending}
            refreshing={pnpm.refresh.isPending}
            onRefresh={() => pnpm.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((i) => /pnpm/i.test(i.name))}
          ok={t("node.pnpm.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}
