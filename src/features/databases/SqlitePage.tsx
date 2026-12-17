// The SQLite screen (phase 21), under Bancos in the navigation pane: the
// versions of `sqlite3` in bin\sqlite, the download queue, the versions
// available and the integration. The files of the projects are on Bancos.
import { useQuery } from "@tanstack/react-query";

import { getState } from "../../lib/api";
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

export function SqlitePage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const catalog = useCatalog("sqlite");
  // The backups and imports of the files stay on Bancos.
  const jobs = useJobs().filter((j) => j.tool === "sqlite" && !j.kind.startsWith("db-"));

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  return (
    <>
      <ToolHeader tool="sqlite" snap={s.sqlite} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions tool="sqlite" title={versionsTitle("sqlite")} snap={s.sqlite} catalog={catalog.catalog.data}>
          <SettingsCard
            icon={<FluentIcon glyph={G.info} size={20} />}
            title={t("databases.sqlite.pathTitle")}
            description={t("databases.sqlite.pathText")}
          />
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="sqlite"
            catalog={catalog.catalog.data}
            loading={catalog.catalog.isPending}
            refreshing={catalog.refresh.isPending}
            onRefresh={() => catalog.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((i) => i.name.toLowerCase().includes("sqlite"))}
          ok={t("databases.sqlite.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}
