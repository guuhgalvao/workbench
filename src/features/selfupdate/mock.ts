// Sample data for `npm run dev`: the update of Workbench itself. Loaded by
// lib/mock.ts, only in a plain browser. `?update=<state>` picks the state:
// none, new, checking, downloading, stopping, error, done or reverted.
import { version as appVersion } from "../../../package.json";
import { UNHANDLED } from "../../lib/mock";
import type { Release, UpdateView } from "./api";

const release: Release = {
  version: "0.99.0",
  prerelease: false,
  date: "2026-12-20",
  notes: "### Features\n\n- a new screen for the example\n\n### Fixes\n\n- the example no longer closes by itself",
  size: 8_912_000,
};

const base: UpdateView = {
  current: appVersion,
  auto: false,
  channel: "stable",
  checkedAt: null,
  available: null,
  rollback: null,
  busy: null,
  last: null,
  error: null,
};
const found: UpdateView = { ...base, checkedAt: "2026-12-20T09:15:00", available: release, rollback: "0.22.0" };
const last = { kind: "update", from: "0.22.0", to: appVersion, notes: release.notes, error: null } as const;

const STATES: Record<string, UpdateView> = {
  none: { ...base, checkedAt: "2026-12-20T09:15:00" },
  new: found,
  checking: { ...base, busy: { kind: "checking" } },
  downloading: {
    ...found,
    busy: {
      kind: "preparing",
      to: release.version,
      stage: { stage: "downloading", file: "workbench-0.99.0.zip", done: 4_100_000, total: 8_912_000 },
    },
  },
  stopping: { ...found, busy: { kind: "stopping", to: release.version } },
  error: { ...found, error: "Workbench.exe is not signed, and this Workbench is (by SignPath Foundation)" },
  done: { ...base, rollback: "0.22.0", last: { ...last, phase: "done" } },
  reverted: {
    ...found,
    last: {
      ...last,
      from: appVersion,
      to: release.version,
      phase: "reverted",
      error: "Workbench 0.99.0 did not answer in 60 s",
    },
  },
};

let view = STATES[new URLSearchParams(location.search).get("update") ?? ""] ?? base;
const changed = () => window.dispatchEvent(new CustomEvent("mock:self-update-changed"));

export async function selfUpdateMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_self_update":
      return view;
    case "check_self_update":
      view = { ...view, checkedAt: "2026-12-20T09:15:00", available: release };
      changed();
      return view;
    case "set_self_update_settings":
      view = { ...view, auto: !!args?.auto, channel: args?.channel as UpdateView["channel"] };
      return view;
    case "dismiss_self_update":
      view = { ...view, last: null, error: null };
      changed();
      return null;
    case "plan_self_update":
      return {
        from: view.current,
        to: args?.version ?? view.rollback,
        date: args?.version ? release.date : "2026-12-01",
        size: args?.version ? release.size : null,
        notes: args?.version ? release.notes : "",
        services: ["Nginx 1.30.5", "MySQL 8.4.11"],
        shares: 1,
        queueBusy: false,
      };
    case "apply_self_update":
    case "rollback_self_update":
      view = { ...view, busy: { kind: "stopping", to: String(args?.version ?? view.rollback) } };
      changed();
      return null;
    default:
      return UNHANDLED;
  }
}
