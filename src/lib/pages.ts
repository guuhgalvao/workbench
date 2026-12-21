// The pages of the window (phase 17): one registry for the navigation pane,
// the breadcrumb, the search, the headers and the `navigate` event. The ids
// are the contract with the tray and `window::open_page`: they never change.

import type { IconName } from "../components/icons/AppIcon";
import type { TextKey } from "./i18n";

export type Page =
  | "services"
  | "projects"
  | "new-project"
  | "php"
  | "extensions"
  | "profile"
  | "node"
  | "pnpm"
  | "yarn"
  | "bun"
  | "deno"
  | "python"
  | "uv"
  | "java"
  | "composer"
  | "git"
  | "clis"
  | "databases"
  | "mysql"
  | "postgresql"
  | "sqlite"
  | "mail"
  | "sites"
  | "domains"
  | "nginx"
  | "doctor"
  | "cleanup"
  | "settings";

/** The color of a page's icon (`--area-<name>` in tokens.css). */
export type Area = "home" | "projects" | "php" | "node" | "python" | "java" | "data" | "mail" | "web" | "system";

/** Where a page sits in the navigation pane. */
export type Group = "top" | "languages" | "services" | "web" | "system";

export type PageInfo = {
  id: Page;
  group: Group;
  area: Area;
  icon: IconName;
  /** The page above it (the breadcrumb, the cards of the parent). A page
   *  with a parent is not in the navigation pane: the parent is marked. */
  parent?: Page;
  /** Not among the cards of its parent (opened by a button of it). */
  hidden?: boolean;
};

const info = (id: Page, group: Group, area: Area, icon: IconName, extra: Partial<PageInfo> = {}): PageInfo => ({
  id,
  group,
  area,
  icon,
  ...extra,
});

/** In the order of the navigation pane. */
export const PAGE_LIST: PageInfo[] = [
  info("services", "top", "home", "dashboard"),
  info("projects", "top", "projects", "projects"),
  info("new-project", "top", "projects", "new-project", { parent: "projects", hidden: true }),
  info("git", "top", "projects", "git", { parent: "projects" }),
  info("clis", "top", "projects", "clis", { parent: "projects" }),
  info("php", "languages", "php", "php"),
  info("extensions", "languages", "php", "extensions", { parent: "php" }),
  info("composer", "languages", "php", "composer", { parent: "php" }),
  info("profile", "languages", "php", "profile", { parent: "php" }),
  info("node", "languages", "node", "node"),
  info("pnpm", "languages", "node", "pnpm", { parent: "node" }),
  info("yarn", "languages", "node", "yarn", { parent: "node" }),
  info("bun", "languages", "node", "bun", { parent: "node" }),
  info("deno", "languages", "node", "deno", { parent: "node" }),
  info("python", "languages", "python", "python"),
  info("uv", "languages", "python", "uv", { parent: "python" }),
  info("java", "languages", "java", "java"),
  info("databases", "services", "data", "databases"),
  info("mysql", "services", "data", "mysql", { parent: "databases" }),
  info("postgresql", "services", "data", "postgresql", { parent: "databases" }),
  info("sqlite", "services", "data", "sqlite", { parent: "databases" }),
  info("mail", "services", "mail", "mail"),
  info("sites", "web", "web", "sites"),
  info("domains", "web", "web", "domains"),
  info("nginx", "web", "web", "nginx"),
  info("doctor", "system", "system", "doctor"),
  info("cleanup", "system", "system", "cleanup"),
  info("settings", "system", "system", "settings"),
];

/** The groups of the pane that fold (accordion), with their title and icon. */
export const FOLDING: { id: Group; title: TextKey; icon: IconName }[] = [
  { id: "languages", title: "common.groups.languages" as TextKey, icon: "languages" },
  { id: "services", title: "common.groups.services" as TextKey, icon: "services-group" },
  { id: "web", title: "common.groups.web" as TextKey, icon: "web" },
];

export const PAGES: Page[] = PAGE_LIST.map((p) => p.id);
export const PAGE: Record<Page, PageInfo> = Object.fromEntries(PAGE_LIST.map((p) => [p.id, p])) as Record<
  Page,
  PageInfo
>;

export const isPage = (p: unknown): p is Page => typeof p === "string" && (PAGES as string[]).includes(p);

/** The catalog part of a page: `new-project` → `newProject`. */
const part = (id: Page) => id.replace(/-(\w)/g, (_, c: string) => c.toUpperCase());

export const titleKey = (id: Page) => `common.pages.${part(id)}.title` as TextKey;
export const descriptionKey = (id: Page) => `common.pages.${part(id)}.description` as TextKey;
export const keywordsKey = (id: Page) => `common.pages.${part(id)}.keywords` as TextKey;

/** The page of the navigation pane that stands for a page: itself, or the
 *  page above it. */
export const navPageOf = (id: Page): Page => PAGE[id].parent ?? id;

/** The pages right below one (the cards of a parent page). */
export const childrenOf = (id: Page) => PAGE_LIST.filter((p) => p.parent === id && !p.hidden);

/** The CSS color of an area. */
export const areaColor = (a: Area) => `var(--area-${a})`;
