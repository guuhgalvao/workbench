// Bun and Deno screens (phase 19), under Node in the navigation pane: the
// versions in bin\bun and bin\deno, their folders, the download queue, the
// versions available and the integration. Their own `upgrade` is not blocked
// (the Doctor says when the program is not the one that was installed).
import { useQuery } from "@tanstack/react-query";

import { getState, getToolPaths, type Tool, type ToolSnapshot } from "../../lib/api";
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

function RuntimePage({ tool, onShowDoctor }: { tool: Extract<Tool, "bun" | "deno">; onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const paths = useQuery({ queryKey: ["tool-paths"], queryFn: getToolPaths, staleTime: Infinity });
  const catalog = useCatalog(tool);
  const jobs = useJobs().filter((j) => j.tool === tool);

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  const snap: ToolSnapshot = s[tool];
  const p = paths.data;
  const folders =
    p &&
    (tool === "bun"
      ? t("node.bun.paths", { home: p.bunHome, cache: p.bunCache, bin: p.bunGlobalBin })
      : t("node.deno.paths", { home: p.denoHome, cache: p.denoCache, bin: p.denoGlobalBin }));
  return (
    <>
      <ToolHeader tool={tool} snap={snap} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions tool={tool} title={versionsTitle(tool)} snap={snap} catalog={catalog.catalog.data}>
          <SettingsCard
            icon={<FluentIcon glyph={G.info} size={20} />}
            title={t("node.runtime.upgrade")}
            description={t(tool === "bun" ? "node.bun.upgradeText" : "node.deno.upgradeText")}
          />
          {folders && (
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t(tool === "bun" ? "node.bun.folders" : "node.deno.folders")}
              description={<span className="selectable text-mono break-all">{folders}</span>}
            />
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool={tool}
            catalog={catalog.catalog.data}
            loading={catalog.catalog.isPending}
            refreshing={catalog.refresh.isPending}
            onRefresh={() => catalog.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((i) => i.name.toLowerCase().includes(tool))}
          ok={t(tool === "bun" ? "node.bun.integrated" : "node.deno.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}

export const BunPage = (p: { onShowDoctor: () => void }) => <RuntimePage tool="bun" {...p} />;
export const DenoPage = (p: { onShowDoctor: () => void }) => <RuntimePage tool="deno" {...p} />;
