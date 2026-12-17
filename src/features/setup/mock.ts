// Sample data for `npm run dev`: the assistant of a new root. Loaded by
// lib/mock.ts, only in a plain browser.
import { UNHANDLED } from "../../lib/mock";
import type { Item, Request, SetupPlan, SetupView } from "./api";

const ITEMS: [Item, Item | null][] = [
  ["php", null],
  ["composer", "php"],
  ["node", null],
  ["pnpm", null],
  ["yarn", "node"],
  ["bun", null],
  ["deno", null],
  ["python", null],
  ["uv", "python"],
  ["java", null],
  ["git", null],
  ["sqlite", null],
  ["nginx", null],
  ["share", "nginx"],
  ["mysql", null],
  ["postgresql", null],
  ["postgis", "postgresql"],
  ["mailpit", null],
];

const view: SetupView = {
  needed: true,
  running: false,
  realRoot: true,
  items: ITEMS.map(([item, requires]) => ({ item, requires })),
  found: [
    { item: "php", folder: "C:\\laragon\\bin\\php\\php-8.3.10-nts-Win32-vs16-x64", version: "8.3.10", source: "laragon" },
    { item: "node", folder: "C:\\Program Files\\nodejs", version: "22.11.0", source: "system-path" },
  ],
  suggested: [
    { item: "php", version: "8.3" },
    { item: "composer" },
    { item: "node", version: "22" },
    { item: "pnpm" },
    { item: "nginx" },
    { item: "mysql" },
    { item: "mailpit" },
  ],
  stopped: null,
};

function plan(request: Request): SetupPlan {
  const has = (i: Item) => request.picks.some((p) => p.item === i);
  return {
    request,
    added: has("composer") && !has("php") ? [{ item: "php", neededBy: "composer" }] : [],
    steps: [],
    downloads: request.picks
      .filter((p) => p.item !== "postgis")
      .map((p) => ({ item: p.item, version: p.version ?? "1.0.0", installed: false, problem: null })),
    factsAdmin: request.dns,
    needsPassword: has("mysql") || has("postgresql"),
    scriptsBlocked: has("node") ? "Restricted" : null,
  };
}

export async function setupMock(cmd: string, args?: Record<string, unknown>) {
  switch (cmd) {
    case "get_setup":
      return view;
    case "plan_setup":
      return plan(args!.request as Request);
    case "new_setup_password":
      return Array.from({ length: 20 }, () => "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789"[Math.floor(Math.random() * 56)]).join("");
    case "start_setup":
    case "finish_setup":
    case "discard_setup":
      return null;
  }
  return UNHANDLED;
}
