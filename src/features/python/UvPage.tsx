// uv screen (phase 14), under Python in the navigation pane: the versions in
// bin\uv, its folders, its download queue, the versions available and the
// integration. uv uses only the Pythons of Workbench (UV_PYTHON_DOWNLOADS=never).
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

export function UvPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const paths = useQuery({ queryKey: ["tool-paths"], queryFn: getToolPaths, staleTime: Infinity });
  const uv = useCatalog("uv");
  const jobs = useJobs().filter((j) => j.tool === "uv");

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  return (
    <>
      <ToolHeader tool="uv" snap={s.uv} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions tool="uv" title={versionsTitle("uv")} snap={s.uv} catalog={uv.catalog.data}>
          <SettingsCard
            icon={<FluentIcon glyph={G.info} size={20} />}
            title={t("python.uv.onlyWorkbench")}
            description={t("python.uv.onlyWorkbenchText")}
          />
          {paths.data && (
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("python.uv.folders")}
              description={
                <span className="selectable text-mono break-all">
                  {t("python.uv.paths", {
                    cache: paths.data.uvCache,
                    tools: paths.data.uvTools,
                    bin: paths.data.uvToolBin,
                  })}
                </span>
              }
            />
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="uv"
            catalog={uv.catalog.data}
            loading={uv.catalog.isPending}
            refreshing={uv.refresh.isPending}
            onRefresh={() => uv.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((i) => /\\uv\\|\bUV_/i.test(i.name))}
          ok={t("python.uv.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}
