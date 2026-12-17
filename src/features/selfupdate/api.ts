// The update of Workbench itself (phase 24): `src-tauri/src/selfupdate.rs`.
import { useEffect } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { call, on, type Stage } from "../../lib/api";

export type UpdateChannel = "stable" | "pre";

export type Release = {
  version: string;
  prerelease: boolean;
  /** `yyyy-mm-dd`. */
  date: string;
  /** Markdown of the release, shown as plain text. */
  notes: string;
  size: number | null;
};

export type UpdateView = {
  current: string;
  auto: boolean;
  channel: UpdateChannel;
  checkedAt: string | null;
  available: Release | null;
  rollback: string | null;
  busy:
    | { kind: "checking" }
    | { kind: "preparing"; to: string; stage: Stage | null }
    | { kind: "stopping"; to: string }
    | null;
  last: {
    kind: "update" | "rollback";
    from: string;
    to: string;
    phase: "done" | "reverted" | "abandoned";
    error: string | null;
    notes: string;
  } | null;
  error: string | null;
};

export type UpdatePlan = {
  from: string;
  to: string;
  date: string;
  size: number | null;
  notes: string;
  services: string[];
  shares: number;
  queueBusy: boolean;
};

const KEY = ["self-update"];

export const checkSelfUpdate = () => call<UpdateView>("check_self_update");
export const setSelfUpdateSettings = (auto: boolean, channel: UpdateChannel) =>
  call<UpdateView>("set_self_update_settings", { auto, channel });
export const dismissSelfUpdate = () => call<void>("dismiss_self_update");
/** `null`: going back to the version of before. */
export const planSelfUpdate = (version: string | null) => call<UpdatePlan>("plan_self_update", { version });
export const applySelfUpdate = (version: string) => call<void>("apply_self_update", { version });
export const rollbackSelfUpdate = () => call<void>("rollback_self_update");

/** The state of the update, read again at each `self-update-changed`. */
export function useSelfUpdate() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = on<void>("self-update-changed", () => void qc.invalidateQueries({ queryKey: KEY }));
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
  return useQuery({ queryKey: KEY, queryFn: () => call<UpdateView>("get_self_update") });
}
