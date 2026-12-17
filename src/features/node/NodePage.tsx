// Node screen (phase 7): the versions in bin\node, the download queue, the
// versions available, a terminal for a project (.nvmrc, .node-version,
// engines.node) and the integration. pnpm has its own screen (PnpmPage).
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  getAppSettings,
  getState,
  getToolPaths,
  installToolVersion,
  setPackageManager,
  type PackageManagerId,
  type ToolSnapshot,
} from "../../lib/api";
import { detectProject, pickProject, type ProjectView } from "./api";
import { openProjectTerminal } from "../projects/api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { useT } from "../../lib/i18n";
import { InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { Segmented } from "../../components/settings/Segmented";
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

// ------------------------------------------------------------- project

function ProjectGroup({ node }: { node: ToolSnapshot }) {
  const t = useT();
  const qc = useQueryClient();
  const [project, setProject] = useState<ProjectView | null>(null);
  const pick = useMutation({
    mutationFn: pickProject,
    onSuccess: (p) => p && setProject(p),
  });
  const again = useMutation({
    mutationFn: (dir: string) => detectProject(dir),
    onSuccess: setProject,
  });
  const terminal = useMutation({
    mutationFn: ({ dir, name }: { dir: string; name: string | null }) => openProjectTerminal(dir, name),
  });
  const install = useMutation({
    mutationFn: (name: string) => installToolVersion("node", name),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["jobs"] }),
  });
  // A job ended: detect again (the version may be installed now).
  useEffect(() => {
    if (project) again.mutate(project.dir);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [node.versions.length]);
  const r = project?.resolution ?? null;
  const source = r
    ? { nvmrc: ".nvmrc", "node-version": ".node-version", engines: "package.json (engines.node)" }[r.spec.source]
    : null;
  return (
    <SettingsGroup title={t("node.project.title")}>
      <SettingsCard
        icon={<FluentIcon glyph={G.terminal} size={20} />}
        title={t("node.project.terminal")}
        description={t("node.project.terminalDescription")}
      >
        <Button disabled={pick.isPending} onClick={() => pick.mutate()}>
          <FluentIcon glyph={G.folder} />
          {t("node.project.pick")}
        </Button>
      </SettingsCard>
      {project && (
        <SettingsCard
          icon={<FluentIcon glyph={G.code} size={20} />}
          title={<span className="selectable text-mono break-all">{project.dir}</span>}
          description={
            !r
              ? node.active
                ? t("node.project.noFileActive", { version: node.active })
                : t("node.project.noFile")
              : !r.understood
                ? t("node.project.notUnderstood", { source: source!, raw: r.spec.raw })
                : r.installed
                  ? t("node.project.uses", { source: source!, raw: r.spec.raw, version: r.installed.version })
                  : r.suggestion
                    ? t("node.project.suggest", { source: source!, raw: r.spec.raw, version: r.suggestion.version })
                    : t("node.project.noneFits", { source: source!, raw: r.spec.raw })
          }
        >
          {r && r.understood && !r.installed && r.suggestion ? (
            <Button variant="accent" disabled={install.isPending} onClick={() => install.mutate(r.suggestion!.name)}>
              <FluentIcon glyph={G.download} />
              {t("node.project.install", { version: r.suggestion.version })}
            </Button>
          ) : (
            <Button
              variant="accent"
              disabled={terminal.isPending || (!!r && r.understood && !r.installed) || (!r && !node.active)}
              onClick={() => terminal.mutate({ dir: project.dir, name: null })}
            >
              <FluentIcon glyph={G.terminal} />
              {t("versions.tool.openTerminal")}
            </Button>
          )}
        </SettingsCard>
      )}
      {(pick.isError || terminal.isError || install.isError) && (
        <InfoBar
          status="error"
          title={t("node.project.failed")}
          detail={String(pick.error ?? terminal.error ?? install.error)}
        />
      )}
    </SettingsGroup>
  );
}

// ------------------------------------------------------------- default manager

const MANAGER_LABEL: Record<PackageManagerId, string> = { pnpm: "pnpm", npm: "npm", yarn: "Yarn", bun: "Bun" };

/** "Gerenciador padrão" (phase 19): what a new app, a kit of Laravel and a
 *  project without a lockfile use. Automatic is the behavior before. */
function ManagerGroup() {
  const t = useT();
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: getAppSettings });
  const save = useMutation({
    mutationFn: (m: PackageManagerId | null) => setPackageManager(m),
    onSuccess: (s) => qc.setQueryData(["app-settings"], s),
  });
  const s = state.data;
  if (!s) return null;
  const have: Record<PackageManagerId, boolean> = {
    npm: s.node.versions.length > 0,
    pnpm: s.pnpm.versions.length > 0,
    yarn: s.yarn.versions.length > 0,
    bun: s.bun.versions.length > 0,
  };
  const chosen = settings.data?.node?.packageManager ?? null;
  type Choice = PackageManagerId | "auto";
  const options: { value: Choice; label: string }[] = [
    { value: "auto", label: t("node.manager.auto") },
    ...(["pnpm", "npm", "yarn", "bun"] as const)
      .filter((m) => have[m] || m === chosen)
      .map((m) => ({ value: m as Choice, label: MANAGER_LABEL[m] })),
  ];
  return (
    <SettingsGroup title={t("node.manager.title")}>
      <SettingsCard
        icon={<FluentIcon glyph={G.package} size={20} />}
        title={t("node.manager.default")}
        description={t(chosen ? "node.manager.chosenText" : "node.manager.autoText", { manager: chosen ? MANAGER_LABEL[chosen] : "" })}
      >
        <Segmented<Choice>
          label={t("node.manager.default")}
          options={options}
          value={chosen ?? "auto"}
          disabled={save.isPending}
          onChange={(v) => save.mutate(v === "auto" ? null : v)}
        />
      </SettingsCard>
      {save.isError && <InfoBar status="error" title={t("node.project.failed")} detail={String(save.error)} />}
    </SettingsGroup>
  );
}

// ------------------------------------------------------------- page

export function NodePage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const paths = useQuery({ queryKey: ["tool-paths"], queryFn: getToolPaths, staleTime: Infinity });
  const node = useCatalog("node");
  const jobs = useJobs().filter((j) => j.tool === "node");

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  const ltsOf = (version: string) =>
    (node.catalog.data?.entries ?? []).find((e) => e.version.split(".")[0] === version.split(".")[0])?.lts;

  return (
    <>
      <ToolHeader tool="node" snap={s.node} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions tool="node" title={versionsTitle("node")} snap={s.node} catalog={node.catalog.data} ltsOf={ltsOf}>
          {paths.data && (
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("node.page.npmCache")}
              description={<span className="selectable text-mono break-all">{paths.data.npmCache}</span>}
            />
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="node"
            catalog={node.catalog.data}
            loading={node.catalog.isPending}
            refreshing={node.refresh.isPending}
            onRefresh={() => node.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ManagerGroup />

        <ProjectGroup node={s.node} />

        <ToolIntegration
          items={s.integration.items.filter((i) => /\\node\\/i.test(i.name))}
          ok={t("node.page.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}
