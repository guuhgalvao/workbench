import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { getCatalog, getState, useVersion } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { type CheckStatus, runDoctor } from "../doctor/api";
import { FluentIcon, G } from "../../components/FluentIcon";
import {
  InfoBar,
  LoadingState,
  PageHeader,
  SettingsCard,
  SettingsGroup,
} from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { scrollToSection, useNavigation } from "../../lib/navigation";
import { editIni, openFolder, openTerminal } from "./api";
import { VersionCard } from "./VersionCard";
import { AvailableGroup, hasPackage, JobsGroup, useDeletePackage, useJobs } from "../../components/Downloads";
import { ToolIntegration } from "../../components/ToolParts";
import { RemoveDialog, UpdateDialog } from "../../components/VersionDialogs";

/** Profile warnings per build folder name, from the doctor. */
function issuesByBuild(report: CheckStatus[] | undefined) {
  const out = new Map<string, number>();
  for (const f of report?.find((c) => c.check === "profile")?.findings ?? []) {
    if (f.severity === "info" || !f.subject) continue;
    out.set(f.subject, (out.get(f.subject) ?? 0) + 1);
  }
  return out;
}

export function PhpPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const doctor = useQuery({ queryKey: ["doctor"], queryFn: runDoctor });
  const catalog = useQuery({
    queryKey: ["catalog"],
    queryFn: () => getCatalog(false),
    staleTime: 60_000,
  });
  const refresh = useMutation({
    mutationFn: () => getCatalog(true),
    onSuccess: (c) => qc.setQueryData(["catalog"], c),
  });
  const jobs = useJobs().filter((j) => j.tool === "php");
  const [updating, setUpdating] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const drop = useDeletePackage("php");
  const { open } = useNavigation();
  const run = useMutation({ mutationFn: (f: () => Promise<unknown>) => f() });
  const use = useMutation({
    mutationFn: useVersion,
    onSuccess: (s) => {
      qc.setQueryData(["state"], s);
      qc.invalidateQueries({ queryKey: ["doctor"] });
    },
  });

  if (state.isPending)
    return (
      <>
        <PageHeader />
        <LoadingState />
      </>
    );
  if (state.isError)
    return (
      <>
        <PageHeader />
        <InfoBar status="error" title={t("common.states.readFailed")} detail={String(state.error)} />
      </>
    );

  const s = state.data;
  const issues = doctor.data ? issuesByBuild(doctor.data) : undefined;
  const errors = doctor.data?.filter((c) => c.state === "error").length ?? 0;
  const activeBuild = s.builds.find((b) => b.active);

  return (
    <>
      <PageHeader
        subtitle={
          s.active ? (
            <>
              {t("php.page.active", { version: s.active })} <span className="text-fg-3">· bin\php\current</span>
            </>
          ) : (
            (s.active_problem ?? t("php.page.noActive"))
          )
        }
        commands={
          <CommandBar
            primary={[
              {
                label: t("versions.tool.installVersion"),
                glyph: G.download,
                accent: true,
                onClick: () => scrollToSection(t("versions.available.title")),
              },
              ...(activeBuild
                ? [
                    {
                      label: t("versions.tool.terminalBtn"),
                      title: t("versions.tool.terminal"),
                      glyph: G.terminal,
                      onClick: () => run.mutate(() => openTerminal(activeBuild.name)),
                    },
                  ]
                : []),
              { label: t("common.pages.extensions.title"), glyph: G.package, onClick: () => open("extensions") },
              { label: t("common.pages.profile.title"), glyph: G.sliders, onClick: () => open("profile") },
            ]}
            more={
              activeBuild
                ? [
                    { label: t("php.card.editIni"), glyph: G.edit, onSelect: () => run.mutate(() => editIni(activeBuild.name)) },
                    { label: t("versions.tool.openFolder"), glyph: G.folder, onSelect: () => run.mutate(() => openFolder(activeBuild.name)) },
                  ]
                : []
            }
          />
        }
      />
      {run.isError && (
        <div className="mt-3">
          <InfoBar status="error" title={t("common.service.failedAction")} detail={String(run.error)} />
        </div>
      )}
      <div className="flex flex-col gap-1 pb-10">
        {(s.active_problem || errors > 0) && (
          <div className="mt-3">
            <InfoBar
              status="error"
              title={t("common.doctor.problems")}
              action={<Button onClick={onShowDoctor}>{t("versions.tool.showDoctor")}</Button>}
            >
              {s.active_problem ?? t("common.doctor.checksFailed", { count: errors })}
            </InfoBar>
          </div>
        )}
        {use.isError && (
          <div className="mt-3">
            <InfoBar status="error" title={t("versions.tool.switchFailed")} detail={String(use.error)} />
          </div>
        )}

        {drop.isError && (
          <div className="mt-3">
            <InfoBar status="error" title={t("versions.available.deletePackageFailed")} detail={String(drop.error)} />
          </div>
        )}

        <SettingsGroup title={t("php.page.installed")}>
          {s.builds.length === 0 && (
            <SettingsCard icon={<FluentIcon glyph={G.info} size={20} />} title={t("php.page.none")} />
          )}
          {s.builds.map((b) => (
            <VersionCard
              key={b.name}
              build={b}
              issues={issues?.get(b.name) ?? (issues ? 0 : undefined)}
              switching={use.isPending}
              onUse={() => use.mutate(b.name)}
              update={catalog.data?.updates.find((u) => u.from === b.name)}
              onUpdate={() => setUpdating(b.name)}
              onRemove={() => setRemoving(b.name)}
              only={s.builds.length === 1}
              onDeletePackage={
                hasPackage(catalog.data?.packages, b.name) ? () => drop.mutate(b.name) : undefined
              }
            />
          ))}
        </SettingsGroup>

        <JobsGroup jobs={jobs} />

        <AvailableGroup
          catalog={catalog.data}
          loading={catalog.isPending}
          refreshing={refresh.isPending}
          onRefresh={() => refresh.mutate()}
          jobs={jobs}
        />

        <ToolIntegration items={s.integration.items} ok={t("php.page.integrated")} onShowDoctor={onShowDoctor} />
      </div>
      <UpdateDialog name={updating} onClose={() => setUpdating(null)} />
      <RemoveDialog name={removing} onClose={() => setRemoving(null)} />
    </>
  );
}
