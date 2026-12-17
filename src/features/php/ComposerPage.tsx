// Composer screen (phase 18), under PHP in the navigation pane: the versions in
// bin\composer, the versions available (stable, LTS and previews), the global
// packages, the cache and the kinds and hosts of auth.json (never a token).
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";

import { getComposerInfo, getState } from "../../lib/api";
import { formatSize } from "../../lib/format";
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
import { FixDialog } from "../doctor/FixDialog";

export function ComposerPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  // The versions (and the active one) decide `standing` and the launchers, so
  // they are part of the key: a migration, an install or a `use` refetches.
  const sig = state.data ? `${state.data.composer.active ?? ""}|${state.data.composer.versions.length}` : "";
  const info = useQuery({ queryKey: ["composer-info", sig], queryFn: getComposerInfo, enabled: !state.isPending });
  const composer = useCatalog("composer");
  const jobs = useJobs().filter((j) => j.tool === "composer");
  const [migrating, setMigrating] = useState(false);

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  const i = info.data;
  return (
    <>
      <ToolHeader tool="composer" snap={s.composer} />
      <div className="flex flex-col gap-1 pb-10">
        {i?.standing.state === "unmanaged" && (
          <InfoBar status="warning" title={t("php.composer.migrate.title")}>
            <p>{t("php.composer.migrate.text")}</p>
            <div className="mt-2">
              <Button variant="accent" onClick={() => setMigrating(true)}>
                {t("php.composer.migrate.button")}
              </Button>
            </div>
          </InfoBar>
        )}
        {!s.active && <InfoBar status="warning" title={t("php.composer.noPhp")} />}

        <ToolVersions tool="composer" title={versionsTitle("composer")} snap={s.composer} catalog={composer.catalog.data}>
          {i && (
            <>
              <SettingsCard
                icon={<FluentIcon glyph={G.package} size={20} />}
                title={t("php.composer.globals.title")}
                description={
                  i.globals.length > 0 ? (
                    <span className="selectable text-mono break-all">
                      {i.globals.map((g) => `${g.name} ${g.constraint}`).join(" · ")}
                      {i.bins.length > 0 && (
                        <span className="text-fg-3"> — {t("php.composer.globals.bins", { list: i.bins.join(", ") })}</span>
                      )}
                    </span>
                  ) : (
                    t("php.composer.globals.none")
                  )
                }
              />
              <SettingsCard
                icon={<FluentIcon glyph={G.folder} size={20} />}
                title={t("php.composer.cache.title")}
                description={
                  i.cacheBytes > 0
                    ? t("php.composer.cache.description", { size: formatSize(i.cacheBytes) })
                    : t("php.composer.cache.empty")
                }
              />
              <SettingsCard
                icon={<FluentIcon glyph={G.lock} size={20} />}
                title={t("php.composer.auth.title")}
                description={
                  i.auth.length > 0 ? (
                    <>
                      {t("php.composer.auth.description")}{" "}
                      <span className="selectable text-mono break-all">
                        {i.auth.map((a) => t("php.composer.auth.entry", { kind: a.kind, host: a.host })).join(" · ")}
                      </span>
                    </>
                  ) : (
                    t("php.composer.auth.none")
                  )
                }
              />
            </>
          )}
        </ToolVersions>

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="composer"
            catalog={composer.catalog.data}
            loading={composer.catalog.isPending}
            refreshing={composer.refresh.isPending}
            onRefresh={() => composer.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((x) => /composer/i.test(x.name))}
          ok={t("php.page.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
      <FixDialog fix={migrating ? "migrate-composer" : null} onClose={() => setMigrating(false)} />
    </>
  );
}
