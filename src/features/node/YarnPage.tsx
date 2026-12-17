// Yarn screen (phase 19), under Node in the navigation pane: the versions in
// bin\yarn (Yarn 1 and Yarn 2+ side by side, from the npm registry), the
// version each project asks for, its folders, its download queue, the
// versions available and the integration. The launchers in bin\yarn pick the
// Yarn of each project (yarnPath, packageManager) and never write in it.
import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";

import { getState, getToolPaths, yarnWhich, type YarnWhich } from "../../lib/api";
import { pickProject } from "./api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { useT } from "../../lib/i18n";
import { InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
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

/** What `wb yarn which` says about one folder, in the language of the window. */
function WhichText({ w }: { w: YarnWhich }) {
  const t = useT();
  const c = w.choice;
  const r = w.refusal;
  if (c) {
    switch (c.kind) {
      case "yarn-path":
        return <>{t("node.yarn.which.yarnPath", { script: c.script, rc: c.rc })}</>;
      case "pinned":
        return <>{t("node.yarn.which.pinned", { version: c.version, package: c.package })}</>;
      case "same-major":
        return <>{t("node.yarn.which.sameMajor", { requested: c.requested, version: c.version })}</>;
      case "active":
        return <>{t("node.yarn.which.active", { version: c.version })}</>;
    }
  }
  if (r) {
    switch (r.kind) {
      case "other-manager":
        return <>{t("node.yarn.which.otherManager", { manager: r.manager ?? "" })}</>;
      case "not-installed":
        return <>{t("node.yarn.which.notInstalled", { requested: r.requested ?? "" })}</>;
      case "no-version":
        return <>{t("node.yarn.which.noVersion")}</>;
      default:
        return <>{w.message ?? ""}</>;
    }
  }
  return null;
}

function ProjectGroup() {
  const t = useT();
  const [found, setFound] = useState<YarnWhich | null>(null);
  const pick = useMutation({
    mutationFn: async () => {
      const dir = (await pickProject())?.dir;
      return dir ? yarnWhich(dir) : null;
    },
    onSuccess: (w) => w && setFound(w),
  });
  return (
    <SettingsGroup title={t("node.yarn.project.title")}>
      <SettingsCard
        icon={<FluentIcon glyph={G.code} size={20} />}
        title={t("node.yarn.project.pick")}
        description={t("node.yarn.project.pickText")}
      >
        <Button disabled={pick.isPending} onClick={() => pick.mutate()}>
          <FluentIcon glyph={G.folder} />
          {t("node.project.pick")}
        </Button>
      </SettingsCard>
      {found && (
        <SettingsCard
          icon={<FluentIcon glyph={found.refusal ? G.info : G.check} size={20} />}
          title={<span className="selectable text-mono break-all">{found.folder}</span>}
          description={<WhichText w={found} />}
        />
      )}
      {pick.isError && <InfoBar status="error" title={t("node.project.failed")} detail={String(pick.error)} />}
    </SettingsGroup>
  );
}

export function YarnPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const paths = useQuery({ queryKey: ["tool-paths"], queryFn: getToolPaths, staleTime: Infinity });
  const yarn = useCatalog("yarn");
  const jobs = useJobs().filter((j) => j.tool === "yarn");

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  return (
    <>
      <ToolHeader tool="yarn" snap={s.yarn} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions tool="yarn" title={versionsTitle("yarn")} snap={s.yarn} catalog={yarn.catalog.data}>
          <SettingsCard
            icon={<FluentIcon glyph={G.info} size={20} />}
            title={t("node.yarn.launchers")}
            description={t("node.yarn.launchersText")}
          />
          {paths.data && (
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("node.yarn.folders")}
              description={
                <span className="selectable text-mono break-all">
                  {t("node.yarn.paths", {
                    cache: paths.data.yarnCache,
                    global: paths.data.yarnGlobal,
                    bin: paths.data.yarnGlobalBin,
                    berry: paths.data.yarnBerry,
                  })}
                </span>
              }
            />
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="yarn"
            catalog={yarn.catalog.data}
            loading={yarn.catalog.isPending}
            refreshing={yarn.refresh.isPending}
            onRefresh={() => yarn.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ProjectGroup />

        <ToolIntegration
          items={s.integration.items.filter((i) => /\\yarn(\\|$)/i.test(i.name))}
          ok={t("node.yarn.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}
