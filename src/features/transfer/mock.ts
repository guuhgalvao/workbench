// Sample data for `npm run dev`: export and import. Loaded by lib/mock.ts,
// only in a plain browser.
import { UNHANDLED } from "../../lib/mock";
import type { ExportView, ImportPlan } from "./api";

const view: ExportView = {
  tools: { php: ["8.4.16", "8.3.29"], node: ["22.12.0"], mysql: ["8.4.7"] },
  sites: 3,
  overrides: 1,
  leftOut: [
    { kind: "nginx-extra", count: 1 },
    { kind: "secrets", count: 0 },
  ],
};

const plan: ImportPlan = {
  check: 1,
  fresh: false,
  tools: [
    { item: "php", asked: "8.4.16", version: "8.4.16", action: "keep", activate: false },
    { item: "node", asked: "22.1.0", version: "22.12.0", action: "install", activate: true },
    { item: "mysql", asked: "8.4.7", version: "8.4.7", action: "install", activate: true },
  ],
  databases: ["mysql"],
  files: [
    {
      name: "data\\settings.json",
      hunks: [
        {
          old_start: 1,
          new_start: 1,
          lines: [
            { kind: "same", text: "{" },
            { kind: "added", text: '  "language": "en",' },
          ],
        },
      ],
    },
  ],
  overrides: [],
  conflicts: [{ id: "setting:services.mysql.port", here: "3306", there: "3307", replace: false }],
  notes: [{ code: "import-version-replaced", subject: "node 22.1.0 → 22.12.0" }],
  integration: { userPath: true, autostart: false, shellHook: [] },
};

export function transferMock(cmd: string): unknown {
  switch (cmd) {
    case "get_export":
      return view;
    case "save_export":
      return "D:\\workbench-settings.json";
    case "pick_import_file":
      return "D:\\workbench-settings.json";
    case "plan_import":
      return plan;
    case "start_import":
      return null;
  }
  return UNHANDLED;
}
