// Settings > Tools in use (phase 25): one switch per area. An area that is
// off leaves the pane, the search, the dashboard, the tray and the New
// project, and is not checked; nothing leaves the disk. Also the bar of a
// page of an area that is off, opened by its id (the tray, a link).
import { useMutation, useQueryClient } from "@tanstack/react-query";

import { FluentIcon, G } from "../../components/FluentIcon";
import { AppIcon, type IconName } from "../../components/icons/AppIcon";
import { InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { Switch } from "../../components/ui/switch";
import {
  type Blocker,
  type Feature,
  type FeatureView,
  PAGE_FEATURES,
  setFeature,
  useFeatures,
  useFeatureViews,
} from "../../lib/features";
import { useT, type T } from "../../lib/i18n";
import type { Page } from "../../lib/pages";

const ICON: Record<Feature, IconName | null> = {
  php: "php",
  node: "node",
  python: "python",
  java: "java",
  mysql: "mysql",
  postgresql: "postgresql",
  sqlite: "sqlite",
  mailpit: "mail",
  web: "web",
  share: null,
  git: "git",
  clis: "clis",
};

/** A service of the supervisor, as people know it. */
function serviceName(key: string): string {
  if (key.startsWith("php-")) return `PHP ${key.slice(4)}`;
  if (key.startsWith("share-")) return key.slice(6);
  return (
    { mysql: "MySQL", postgresql: "PostgreSQL", mailpit: "Mailpit", nginx: "Nginx" } as Record<string, string>
  )[key] ?? key;
}

function blockerText(t: T, b: Blocker): string {
  switch (b.kind) {
    case "running":
      return t("settings.features.blocked.running", { service: serviceName(b.service) });
    case "autostart":
      return t("settings.features.blocked.autostart", { service: serviceName(b.service) });
    case "sites":
      return t("settings.features.blocked.sites", { count: b.count });
  }
}

function useSetFeature() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ area, on }: { area: Feature; on: boolean }) => setFeature(area, on),
    onSuccess: (views) => {
      qc.setQueryData<FeatureView[]>(["features"], views);
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
      qc.invalidateQueries({ queryKey: ["conflicts"] });
    },
  });
}

export function FeaturesGroup() {
  const t = useT();
  const views = useFeatureViews();
  const set = useSetFeature();
  if (!views.data) return null;
  return (
    <SettingsGroup title={t("settings.features.group")}>
      <p className="mb-1 text-body text-fg-2">{t("settings.features.intro")}</p>
      {views.data.map((v) => {
        const icon = ICON[v.area];
        const blocked = v.on && v.blockers.length > 0;
        return (
          <SettingsCard
            key={v.area}
            icon={icon ? <AppIcon name={icon} size={20} /> : <FluentIcon glyph={G.share} size={20} />}
            title={t(`settings.features.areas.${v.area}.title` as const)}
            description={
              <>
                {t(`settings.features.areas.${v.area}.description` as const)}
                {!v.installed && <span className="block text-fg-3">{t("settings.features.notInstalled")}</span>}
                {blocked &&
                  v.blockers.map((b, i) => (
                    <span key={i} className="block text-fg-3">
                      {blockerText(t, b)}
                    </span>
                  ))}
              </>
            }
          >
            <span className="text-body text-fg-2">{v.on ? t("common.on") : t("common.off")}</span>
            <Switch
              aria-label={t(`settings.features.areas.${v.area}.title` as const)}
              checked={v.on}
              disabled={blocked || set.isPending}
              onCheckedChange={(on) => set.mutate({ area: v.area, on })}
            />
          </SettingsCard>
        );
      })}
      {set.isError && (
        <InfoBar status="error" title={t("settings.features.error")}>
          {String(set.error)}
        </InfoBar>
      )}
    </SettingsGroup>
  );
}

/** The bar on top of a page whose areas are all off (opened by its id). */
export function FeatureOffBar({ page }: { page: Page }) {
  const t = useT();
  const features = useFeatures();
  const set = useSetFeature();
  const areas = PAGE_FEATURES[page];
  if (!features.ready || !areas || features.pageOn(page)) return null;
  return (
    <div className="mb-4">
      <InfoBar
        status="info"
        title={t("settings.features.offPage.title")}
        action={
          <Button disabled={set.isPending} onClick={() => set.mutate({ area: areas[0], on: true })}>
            {t("settings.features.offPage.turnOn")}
          </Button>
        }
      >
        {t("settings.features.offPage.body")}
      </InfoBar>
    </div>
  );
}
