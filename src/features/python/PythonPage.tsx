// Python screen (phase 14): the versions in bin\python (builds of
// python-build-standalone), the folders of pip, the download queue, the
// versions available and the integration. uv has its own screen, under it.
import { useQuery } from "@tanstack/react-query";

import { getState, getToolPaths } from "../../lib/api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Trans, useT } from "../../lib/i18n";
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

export function PythonPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const paths = useQuery({ queryKey: ["tool-paths"], queryFn: getToolPaths, staleTime: Infinity });
  const python = useCatalog("python");
  const jobs = useJobs().filter((j) => j.tool === "python");

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  return (
    <>
      <ToolHeader tool="python" snap={s.python} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions tool="python" title={versionsTitle("python")} snap={s.python} catalog={python.catalog.data}>
          <SettingsCard
            icon={<FluentIcon glyph={G.info} size={20} />}
            title={t("python.page.lineJunction")}
            description={
              <Trans text={t("python.page.lineJunctionText")} components={{ code: <span className="text-mono" /> }} />
            }
          />
          {paths.data && (
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("python.page.pipFolders")}
              description={
                <span className="selectable text-mono break-all">
                  PIP_CACHE_DIR: {paths.data.pipCache} · PYTHONUSERBASE: {paths.data.pythonUserBase}
                </span>
              }
            />
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="python"
            catalog={python.catalog.data}
            loading={python.catalog.isPending}
            refreshing={python.refresh.isPending}
            onRefresh={() => python.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((i) => /\\python\\|PIP_CACHE_DIR|PYTHONUSERBASE/i.test(i.name))}
          ok={t("python.page.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}
