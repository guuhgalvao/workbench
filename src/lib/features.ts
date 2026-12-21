// "Ferramentas em uso" (phase 25): the areas of the app a person uses. An
// area that is off leaves the navigation pane, the search, the dashboard and
// the New project; its pages still open by id (the tray, a link), with a bar
// that turns it back on.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, useEffect } from "react";
import { call, onSettingsChanged } from "./api";
import type { Page } from "./pages";

export type Feature =
  | "php"
  | "node"
  | "python"
  | "java"
  | "mysql"
  | "postgresql"
  | "sqlite"
  | "mailpit"
  | "web"
  | "share"
  | "git";

/** In the order of Settings > Tools. */
export const FEATURES: Feature[] = [
  "php",
  "node",
  "python",
  "java",
  "mysql",
  "postgresql",
  "sqlite",
  "mailpit",
  "web",
  "share",
  "git",
];

/** Why an area cannot be turned off now (`features::Blocker`). */
export type Blocker =
  | { kind: "running"; service: string }
  | { kind: "autostart"; service: string }
  | { kind: "sites"; count: number };

export type FeatureView = { area: Feature; on: boolean; installed: boolean; blockers: Blocker[] };

export const getFeatures = () => call<FeatureView[]>("get_features");
export const setFeature = (area: Feature, on: boolean) => call<FeatureView[]>("set_feature", { area, on });

/** The areas of a page: it is shown when any of them is on. The pages
 *  without one are always there. */
export const PAGE_FEATURES: Partial<Record<Page, Feature[]>> = {
  php: ["php"],
  extensions: ["php"],
  composer: ["php"],
  profile: ["php"],
  node: ["node"],
  pnpm: ["node"],
  yarn: ["node"],
  bun: ["node"],
  deno: ["node"],
  python: ["python"],
  uv: ["python"],
  java: ["java"],
  databases: ["mysql", "postgresql", "sqlite"],
  mysql: ["mysql"],
  postgresql: ["postgresql"],
  sqlite: ["sqlite"],
  mail: ["mailpit"],
  sites: ["web"],
  domains: ["web"],
  nginx: ["web"],
  git: ["git"],
};

export type Features = {
  /** Loaded: before it, everything is on (nothing flashes away). */
  ready: boolean;
  views: FeatureView[];
  on: (f: Feature) => boolean;
  pageOn: (p: Page) => boolean;
};

export function features(views: FeatureView[] | undefined): Features {
  const off = new Set((views ?? []).filter((v) => !v.on).map((v) => v.area));
  const on = (f: Feature) => !off.has(f);
  return {
    ready: views !== undefined,
    views: views ?? [],
    on,
    pageOn: (p) => PAGE_FEATURES[p]?.some(on) ?? true,
  };
}

/** The areas, refreshed when the settings change (here, in the tray or by an
 *  install). */
export function useFeatures(): Features {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ["features"], queryFn: getFeatures, staleTime: 30_000 });
  useEffect(() => {
    const off = onSettingsChanged(() => qc.invalidateQueries({ queryKey: ["features"] }));
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return features(q.data);
}

/** The pages the navigation pane lists (set by the pane for its parts). */
export const PagesOn = createContext<(p: Page) => boolean>(() => true);
export const usePagesOn = () => useContext(PagesOn);
