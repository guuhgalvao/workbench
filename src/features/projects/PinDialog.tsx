// "Fixar versões…" (phase 22): the `.workbench.json` of a project, one list
// per tool with only what is installed, and the diff before writing. Nothing
// else of the project is touched.
import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { getState, type Snapshot } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { InfoBar } from "../../components/Settings";
import { DiffView } from "../../components/VersionDialogs";
import { applyProjectPin, planProjectPin, type Project, type Runtime } from "./api";

const RUNTIMES: { key: Runtime; label: string; line: number }[] = [
  { key: "php", label: "PHP", line: 2 },
  { key: "node", label: "Node", line: 1 },
  { key: "python", label: "Python", line: 2 },
  { key: "java", label: "Java", line: 1 },
  { key: "bun", label: "Bun", line: 2 },
  { key: "deno", label: "Deno", line: 2 },
];

/** The installed versions of a tool, without the rebuild of PHP. */
function installed(s: Snapshot, key: Runtime): string[] {
  const all =
    key === "php" ? s.builds.map((b) => b.version.split("-")[0]) : s[key].versions.map((v) => v.version);
  return [...new Set(all)];
}

/** The lines first (`22`, `3.12`), then each version. */
function choices(versions: string[], line: number): string[] {
  const lines = versions.map((v) => v.split(".").slice(0, line).join("."));
  return [...new Set([...lines, ...versions])];
}

/** What the file of the folder itself fixes today. */
function pinned(p: Project): Partial<Record<Runtime, string>> {
  const own = p.versions.filter((e) => e.source === "workbench" && e.file.startsWith(`${p.folder}\\`));
  return Object.fromEntries(own.map((e) => [e.runtime, e.raw]));
}

export function PinDialog({ project, onClose }: { project: Project | null; onClose: () => void }) {
  return project ? <Pin key={project.folder} p={project} onClose={onClose} /> : null;
}

function Pin({ p, onClose }: { p: Project; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const [before] = useState(() => pinned(p));
  const [picked, setPicked] = useState<Partial<Record<Runtime, string>>>(before);
  const changes = Object.fromEntries(
    RUNTIMES.filter(({ key }) => (picked[key] ?? "") !== (before[key] ?? "")).map(({ key }) => [
      key,
      picked[key] || null,
    ]),
  );
  const changed = Object.keys(changes).length > 0;
  const plan = useQuery({
    queryKey: ["pin-plan", p.folder, changes],
    queryFn: () => planProjectPin(p.folder, changes),
    enabled: changed,
    gcTime: 0,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: () => applyProjectPin(p.folder, changes, plan.data!.after),
    onSuccess: async () => {
      await qc.invalidateQueries({ queryKey: ["projects"] });
      onClose();
    },
  });
  const rows = state.data
    ? RUNTIMES.map((r) => ({ ...r, options: choices(installed(state.data, r.key), r.line) })).filter(
        // The PHP of a site is chosen in its own settings.
        (r) => !(r.key === "php" && p.site) && (r.options.length > 0 || before[r.key]),
      )
    : [];

  return (
    <ConfirmDialog
      open
      onClose={onClose}
      title={t("projects.pin.title", { name: p.name })}
      description={t("projects.pin.description", { path: `${p.folder}\\.workbench.json` })}
      confirm={t("projects.pin.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={changed && !!plan.data && !plan.data.noop}
      busy={apply.isPending}
    >
      <div className="flex flex-col gap-2">
        {rows.map((r) => (
          <label key={r.key} className="flex items-center justify-between gap-3 text-body">
            <span>{r.label}</span>
            <select
              className="textbox w-56"
              value={picked[r.key] ?? ""}
              onChange={(e) => setPicked({ ...picked, [r.key]: e.target.value })}
            >
              <option value="">{t("projects.pin.free")}</option>
              {before[r.key] && !r.options.includes(before[r.key]!) && (
                <option value={before[r.key]}>{before[r.key]}</option>
              )}
              {r.options.map((o) => (
                <option key={o} value={o}>
                  {o}
                </option>
              ))}
            </select>
          </label>
        ))}
      </div>
      {p.site && <p className="text-caption text-fg-2">{t("projects.pin.sitePhp")}</p>}
      {changed && plan.data && <DiffView hunks={plan.data.diff} what=".workbench.json" />}
      {(plan.isError || apply.isError) && (
        <InfoBar status="error" title={t("projects.pin.failed")} detail={String(plan.error ?? apply.error)} />
      )}
    </ConfirmDialog>
  );
}
