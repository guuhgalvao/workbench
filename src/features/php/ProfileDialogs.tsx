// Confirmations of the profile screen. Each one shows the plan of the core
// first; nothing is written before the confirm button, and Cancelar is the
// default button (the ContentDialog frame of VersionDialogs.tsx).
import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  type ApplyAllPlan,
  applyMigration,
  applyProfileApplyAll,
  applyProfileSave,
  type Draft,
  type IniEdit,
  type Item,
  planMigration,
  planProfileApplyAll,
  planProfileSave,
  planPromote,
  type ProfileSave,
  type ProfileView,
} from "./api";
import { buildLabel, deviationText, issueText, itemText } from "./text";
import { Trans, useT } from "../../lib/i18n";
import { cn } from "../../lib/utils";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Expander, InfoBar } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import {
  Confirm,
  DiffView,
  EditPlan,
  List,
  Loading,
  OverrideChangeView,
  editIsNoop,
} from "../../components/VersionDialogs";

function useInvalidate() {
  const qc = useQueryClient();
  return () => {
    for (const k of ["profile", "migration", "doctor", "extensions", "build-details", "state"])
      qc.invalidateQueries({ queryKey: [k] });
  };
}

/** The part of a save plan shared by both dialogs. */
function SavePlan({ s }: { s: ProfileSave }) {
  const t = useT();
  return (
    <>
      {s.issues.length > 0 && (
        <List
          title={t("php.dialogs.warnings")}
          items={s.issues.map((i) =>
            i.level === "error" ? t("php.dialogs.error", { text: issueText(i) }) : issueText(i),
          )}
          tone="warning"
        />
      )}
      <p className="selectable text-caption text-mono break-all text-fg-2">{s.path}</p>
      <DiffView hunks={s.hunks} what={t("php.dialogs.theProfile")} />
      {s.replaced.length > 0 && (
        <List
          title={t("php.dialogs.replaced")}
          items={s.replaced.map((r) =>
            t("php.dialogs.replacedItem", { build: buildLabel(r.build), item: itemText(r.item), value: r.value }),
          )}
          tone="warning"
        />
      )}
    </>
  );
}

// ----------------------------------------------------------------- save

export function SaveDialog({ draft, onClose }: { draft: Draft | null; onClose: () => void }) {
  const t = useT();
  const invalidate = useInvalidate();
  const plan = useQuery({
    queryKey: ["profile-save-plan", draft],
    queryFn: () => planProfileSave(draft!),
    enabled: draft !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({ mutationFn: applyProfileSave, onSettled: invalidate });
  useEffect(() => {
    if (draft === null) apply.reset();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft]);
  const s = plan.data;
  return (
    <Confirm
      open={draft !== null}
      onClose={onClose}
      title={t("php.dialogs.saveTitle")}
      description={apply.isSuccess ? t("versions.dialogs.remove.done") : t("php.dialogs.saveDescription")}
      confirm={t("php.dialogs.save")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!s && !s.issues.some((i) => i.level === "error") && !apply.isError}
      busy={apply.isPending}
      done={apply.isSuccess}
    >
      <Loading q={plan} what={t("versions.dialogs.planning")} />
      {s && !apply.isSuccess && (
        <>
          <SavePlan s={s} />
          {s.pending_builds.length > 0 && (
            <p className="text-body text-caution">
              {t("php.dialogs.pending", { count: s.pending_builds.length })}
            </p>
          )}
          {s.overrides.map((c) => (
            <OverrideChangeView key={c.path} c={c} />
          ))}
          <p className="text-caption text-fg-2">
            {t("php.dialogs.saveBackup")}
          </p>
        </>
      )}
      {apply.isError && (
        <InfoBar status="error" title={t("php.dialogs.saveFailed")} detail={String(apply.error)} />
      )}
      {apply.data && (
        <InfoBar status="ok" title={t("php.dialogs.saved")}>
          <Trans text={t("php.dialogs.backupAt", { dir: apply.data.backup_dir })} components={{ code: <span className="selectable text-mono" /> }} />
        </InfoBar>
      )}
    </Confirm>
  );
}

// ----------------------------------------------------------------- apply to all

export type ApplyAllRequest =
  | { kind: "draft"; draft: Draft }
  | { kind: "promote"; name: string; item: Item }
  | null;

function BuildPlan({ e }: { e: IniEdit }) {
  const t = useT();
  const lines = e.hunks.reduce(
    (n, h) => n + h.lines.filter((l) => l.kind === "added").length,
    0,
  );
  const status = editIsNoop(e)
    ? t("php.dialogs.noChange")
    : `${t("php.dialogs.lines", { count: lines })}${e.pecl.length ? ` · ${t("php.dialogs.peclToInstall")}` : ""}`;
  return (
    <Expander
      title={buildLabel(e.build)}
      description={
        <>
          {status}
          {e.not_applied.length > 0 && (
            <span className="text-caution">
              {" "}
              · {t("php.dialogs.notApplicable", { count: e.not_applied.length })}
            </span>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-2 px-4 py-3">
        <EditPlan e={e} />
      </div>
    </Expander>
  );
}

export function ApplyAllDialog({ req, onClose }: { req: ApplyAllRequest; onClose: () => void }) {
  const t = useT();
  const invalidate = useInvalidate();
  const plan = useQuery<ApplyAllPlan>({
    queryKey: ["profile-apply-all-plan", req],
    queryFn: () =>
      req!.kind === "draft" ? planProfileApplyAll(req!.draft) : planPromote(req!.name, req!.item),
    enabled: req !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({ mutationFn: applyProfileApplyAll, onSettled: invalidate });
  useEffect(() => {
    if (req === null) apply.reset();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [req]);
  const p = plan.data;
  const out = apply.data;
  const nothing = !!p && p.save.hunks.length === 0 && p.builds.every(editIsNoop);
  const title =
    req?.kind === "promote"
      ? t("php.dialogs.promoteTitle", { item: itemText(req.item), build: buildLabel(req.name) })
      : t("php.dialogs.applyAllTitle");
  return (
    <Confirm
      open={req !== null}
      onClose={onClose}
      title={title}
      description={
        out ? t("versions.dialogs.remove.done") : t("php.dialogs.applyAllDescription")
      }
      confirm={t("php.dialogs.applyAll")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p && !nothing && !p.save.issues.some((i) => i.level === "error") && !apply.isError}
      busy={apply.isPending}
      done={!!out}
    >
      <Loading q={plan} what={t("php.dialogs.generatingAll")} />
      {p && !out && (
        <>
          {nothing && (
            <InfoBar status="ok" title={t("versions.dialogs.ini.nothing")}>
              {t("php.dialogs.nothingAll")}
            </InfoBar>
          )}
          <SavePlan s={p.save} />
          <div className="flex flex-col gap-1">
            {p.builds.map((e) => (
              <BuildPlan key={e.build} e={e} />
            ))}
          </div>
          <p className="text-caption text-fg-2">
            {t("php.dialogs.applyAllBackup")}
          </p>
        </>
      )}
      {apply.isError && (
        <InfoBar status="error" title={t("php.dialogs.nothingWritten")} detail={String(apply.error)} />
      )}
      {out && (
        <>
          <InfoBar status="ok" title={t("php.dialogs.saved")}>
            <Trans text={t("php.dialogs.backupAt", { dir: out.backup_dir })} components={{ code: <span className="selectable text-mono" /> }} />
          </InfoBar>
          <div className="flex flex-col gap-1">
            {out.builds.map((r) => {
              const warn = r.outcome?.warnings ?? [];
              return (
                <InfoBar
                  key={r.build}
                  status={r.error ? "error" : warn.length ? "warning" : "ok"}
                  title={t(
                    r.error
                      ? "php.dialogs.buildError"
                      : r.unchanged
                        ? "php.dialogs.buildUnchanged"
                        : "php.dialogs.buildWritten",
                    { build: buildLabel(r.build) },
                  )}
                >
                  {r.error ??
                    (warn.length ? t("php.dialogs.phpM", { warnings: warn.join(" · ") }) : t("php.dialogs.phpMClean"))}
                </InfoBar>
              );
            })}
          </div>
        </>
      )}
    </Confirm>
  );
}

// ----------------------------------------------------------------- migration

export function MigrationDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const t = useT();
  const invalidate = useInvalidate();
  const plan = useQuery({
    queryKey: ["migration-plan", open],
    queryFn: planMigration,
    enabled: open,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({ mutationFn: applyMigration, onSettled: invalidate });
  useEffect(() => {
    if (!open) apply.reset();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const builds = plan.data?.filter((m) => m.change || m.skipped.length) ?? [];
  return (
    <Confirm
      open={open}
      onClose={onClose}
      title={t("php.dialogs.migrateTitle")}
      description={apply.isSuccess ? t("versions.dialogs.remove.done") : t("php.dialogs.migrateDescription")}
      confirm={t("php.dialogs.migrate")}
      onConfirm={() => apply.mutate()}
      canConfirm={builds.some((m) => m.change) && !apply.isError}
      busy={apply.isPending}
      done={apply.isSuccess}
    >
      <Loading q={plan} what={t("php.dialogs.comparing")} />
      {!apply.isSuccess &&
        builds.map((m) => (
          <div key={m.build} className="flex flex-col gap-1">
            <p className="text-body-strong">PHP {m.version}</p>
            <List
              title={t("php.dialogs.become")}
              items={[
                ...m.settings.map(([k, v]) => `${k} = ${v}`),
                ...m.extensions.map(([n, on]) =>
                  t(on ? "php.deviations.overrideExtensionOn" : "php.deviations.overrideExtensionOff", { name: n }),
                ),
              ]}
            />
            <List
              title={t("php.dialogs.cannot")}
              items={m.skipped.map(deviationText)}
              tone="warning"
            />
          </div>
        ))}
      {apply.isError && (
        <InfoBar status="error" title={t("versions.dialogs.ini.writeFailed")} detail={String(apply.error)} />
      )}
      {apply.isSuccess && (
        <InfoBar status="ok" title={t("php.dialogs.overridesSaved")}>
          {apply.data ? (
            <Trans text={t("php.dialogs.backupAt", { dir: apply.data })} components={{ code: <span className="selectable text-mono" /> }} />
          ) : (
            t("php.dialogs.nothingChanged")
          )}
        </InfoBar>
      )}
    </Confirm>
  );
}

// ----------------------------------------------------------------- add extension

export function AddExtensionDialog({
  open,
  view,
  draft,
  onAdd,
  onClose,
}: {
  open: boolean;
  view: ProfileView;
  draft: Draft;
  onAdd: (name: string) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [filter, setFilter] = useState("");
  useEffect(() => {
    if (!open) setFilter("");
  }, [open]);
  const total = view.builds.length;
  const list = useMemo(
    () =>
      view.available
        .filter((a) => !draft.extensions.includes(a.name))
        .filter((a) => a.name.includes(filter.trim().toLowerCase())),
    [view, draft, filter],
  );
  return (
    <ConfirmDialog
      open={open}
      onClose={onClose}
      width="max-w-[560px]"
      focusCancel={false}
      title={t("php.dialogs.addTitle")}
      description={t("php.dialogs.addDescription")}
    >
          <input
            className="textbox w-full"
            placeholder={t("php.dialogs.search")}
            aria-label={t("php.dialogs.search")}
            value={filter}
            autoFocus
            onChange={(e) => setFilter(e.target.value)}
          />
          <div className="max-h-[320px] overflow-auto rounded-control border border-card-stroke bg-card-secondary">
            {list.length === 0 && <p className="px-3 py-2 text-body text-fg-2">{t("php.dialogs.noExtension")}</p>}
            {list.map((a) => {
              const missing = total - a.builds.length;
              return (
                <div
                  key={a.name}
                  className="flex items-center gap-3 border-t border-divider px-3 py-1.5 first:border-t-0"
                >
                  <div className="min-w-0 flex-1">
                    <div className="text-body">
                      {a.name}
                      {a.kind !== "regular" && (
                        <span className="ms-2 text-caption text-fg-3">
                          {a.kind === "pecl" ? "PECL" : "Zend"}
                        </span>
                      )}
                    </div>
                    <div className={cn("text-caption", missing ? "text-caution" : "text-fg-2")}>
                      {a.kind === "pecl"
                        ? t("php.dialogs.fromPecl")
                        : missing
                          ? t("php.dialogs.dllIn", { count: a.builds.length, total })
                          : t("php.dialogs.dllInAll")}
                    </div>
                  </div>
                  <Button
                    onClick={() => {
                      onAdd(a.name);
                    }}
                  >
                    <FluentIcon glyph={G.add} size={14} />
                    {t("php.profile.add")}
                  </Button>
                </div>
              );
            })}
          </div>
    </ConfirmDialog>
  );
}
