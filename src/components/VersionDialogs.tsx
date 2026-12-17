// Confirmations of the version management: update, move to the Recycle Bin
// and php.ini changes (extension on/off, "Aplicar perfil"). Each one shows
// the plan of the core first; Cancelar is the default button.
import { useEffect, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { applyRemove, applyUpdate, type NotApplied, planRemove, planUpdate } from "../lib/api";
import {
  applyIniEdit,
  type Hunk,
  type IniAction,
  type IniEdit,
  type OverrideChange,
  planIniEdit,
} from "../features/php/api";
import { buildLabel, deviationText, itemText, notAppliedText } from "../features/php/text";
import { formatNumber, formatSize } from "../lib/format";
import { getT, Trans, useT } from "../lib/i18n";
import { cn } from "../lib/utils";
import { InfoBar } from "./Settings";
import { ConfirmDialog } from "./ConfirmDialog";

/** A path inside a translated text (`<code>…</code>`). */
export const CODE = <span className="selectable text-mono" />;

/** The confirmations of this file: the common ConfirmDialog. */
export function Confirm({
  open,
  onClose,
  title,
  description,
  children,
  confirm,
  onConfirm,
  canConfirm,
  busy,
  done,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  description: ReactNode;
  children: ReactNode;
  confirm: string;
  onConfirm: () => void;
  canConfirm: boolean;
  busy: boolean;
  done: boolean;
}) {
  return (
    <ConfirmDialog
      open={open}
      onClose={onClose}
      title={title}
      description={description}
      confirm={confirm}
      onConfirm={onConfirm}
      canConfirm={canConfirm}
      busy={busy}
      done={done}
    >
      {children}
    </ConfirmDialog>
  );
}

export function List({ title, items, tone }: { title: string; items: string[]; tone?: "warning" }) {
  if (items.length === 0) return null;
  return (
    <div className="text-body">
      <p>{title}</p>
      <ul className="my-1 flex flex-col gap-0.5">
        {items.map((t) => (
          <li key={t} className={cn("selectable text-mono", tone === "warning" && "text-caution")}>
            {t}
          </li>
        ))}
      </ul>
    </div>
  );
}

export function NotAppliedList({ items }: { items: NotApplied[] }) {
  const t = useT();
  return (
    <List
      title={t("versions.dialogs.notApplied")}
      items={items.map(notAppliedText)}
      tone="warning"
    />
  );
}

/** Unified diff of a php.ini change. */
export function DiffView({ hunks, what }: { hunks: Hunk[]; what?: string }) {
  const t = useT();
  if (hunks.length === 0)
    return (
      <p className="text-body text-fg-2">
        {t("versions.dialogs.noChange", { what: what ?? t("versions.dialogs.theIni") })}
      </p>
    );
  return (
    <div className="selectable max-h-[280px] shrink-0 overflow-auto rounded-control border border-card-stroke bg-card-secondary py-1 text-mono text-caption">
      {hunks.map((h, i) => (
        <div key={i}>
          <div className="px-3 py-0.5 text-fg-3">
            {t("versions.dialogs.line", { line: h.old_start })}
          </div>
          {h.lines.map((l, j) => (
            <div
              key={j}
              className={cn(
                "px-3 whitespace-pre",
                l.kind === "added" && "bg-success-bg text-success",
                l.kind === "removed" && "bg-critical-bg text-critical",
              )}
            >
              {l.kind === "added" ? "+ " : l.kind === "removed" ? "- " : "  "}
              {l.text}
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

export function Loading({ q, what }: { q: { isPending: boolean; isError: boolean; error: unknown }; what: string }) {
  const t = useT();
  if (q.isPending) return <p className="text-body text-fg-2">{what}</p>;
  if (q.isError)
    return <InfoBar status="error" title={t("versions.dialogs.planFailed")} detail={String(q.error)} />;
  return null;
}

// ----------------------------------------------------------------- update

export function UpdateDialog({ name, onClose }: { name: string | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const [useNew, setUseNew] = useState(true);
  const [keepOld, setKeepOld] = useState(false);
  const plan = useQuery({
    queryKey: ["update-plan", name],
    queryFn: () => planUpdate(name!),
    enabled: name !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: () => applyUpdate(name!, switchTo, removeOld),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["jobs"] });
      onClose();
    },
  });
  useEffect(() => {
    if (name === null) {
      setUseNew(true);
      setKeepOld(false);
      apply.reset();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name]);

  const p = plan.data;
  const r = p?.install.release;
  // The junction moves only when the old build is the active one; the old
  // build can only go once it is no longer active.
  const switchTo = !!p?.active && useNew;
  const canRemove = !p?.active || switchTo;
  const removeOld = canRemove && !keepOld;
  return (
    <Confirm
      open={name !== null}
      onClose={onClose}
      title={r ? t("versions.dialogs.update.titleTo", { version: r.version }) : t("versions.dialogs.update.title")}
      description={t("versions.dialogs.update.description")}
      confirm={t("versions.dialogs.update.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p}
      busy={apply.isPending}
      done={false}
    >
      <Loading q={plan} what={t("versions.dialogs.planning")} />
      {plan.isSuccess && !p && <p className="text-body">{t("versions.dialogs.update.newest")}</p>}
      {p && r && (
        <>
          <div className="text-body">
            <p>
              {buildLabel(p.from)} → PHP {r.version} ({r.compiler})
            </p>
            <p className="text-caption text-fg-2">
              {p.install.zip_ready
                ? t("versions.dialogs.update.zipReady")
                : r.size
                  ? t(
                      r.checksum.kind === "spdx"
                        ? "versions.dialogs.update.downloadSpdx"
                        : "versions.dialogs.update.downloadReleases",
                      { size: formatSize(r.size) },
                    )
                  : t(
                      r.checksum.kind === "spdx"
                        ? "versions.dialogs.update.downloadZipSpdx"
                        : "versions.dialogs.update.downloadZipReleases",
                    )}{" "}
              {t("versions.dialogs.update.iniFromProfile")}
            </p>
          </div>
          {p.report_error && (
            <InfoBar
              status="warning"
              title={t("versions.dialogs.update.compareFailed")}
              detail={p.report_error}
            />
          )}
          <List
            title={t("versions.dialogs.update.notCarried")}
            items={[
              ...p.not_carried.map(deviationText),
              ...p.extra_extensions.map((x) => t("versions.dialogs.update.extraExtension", { name: x })),
            ]}
            tone="warning"
          />
          <div className="flex flex-col gap-2">
            {p.active && (
              <label className="flex items-center gap-2 text-body">
                <input
                  type="checkbox"
                  checked={useNew}
                  onChange={(e) => setUseNew(e.target.checked)}
                />
                {t("versions.dialogs.update.useNew")}
              </label>
            )}
            <label
              className={cn("flex items-center gap-2 text-body", !canRemove && "text-fg-disabled")}
            >
              <input
                type="checkbox"
                checked={removeOld}
                disabled={!canRemove}
                onChange={(e) => setKeepOld(!e.target.checked)}
              />
              {t("versions.dialogs.update.trashOld", { name: buildLabel(p.from) })}
            </label>
            <p className="text-caption text-fg-2">
              {!canRemove
                ? t("versions.dialogs.update.oldActive")
                : removeOld
                  ? t("versions.dialogs.update.uncheckToKeep")
                  : t("versions.dialogs.update.bothKept")}
            </p>
          </div>
        </>
      )}
      {apply.isError && (
        <InfoBar status="error" title={t("versions.dialogs.queueFailed")} detail={String(apply.error)} />
      )}
    </Confirm>
  );
}

// ----------------------------------------------------------------- remove

/** The box of a removal: the downloaded package goes too, unless unmarked. */
export function PackageChoice({
  bytes,
  remove,
  onChange,
}: {
  bytes: number;
  remove: boolean;
  onChange: (v: boolean) => void;
}) {
  const t = useT();
  if (!bytes) return null;
  return (
    <label className="mt-2 flex items-center gap-2 text-body">
      <input type="checkbox" checked={remove} onChange={(e) => onChange(e.target.checked)} />
      {t("versions.dialogs.remove.package", { size: formatSize(bytes) })}
    </label>
  );
}

export function RemoveDialog({ name, onClose }: { name: string | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const plan = useQuery({
    queryKey: ["remove-plan", name],
    queryFn: () => planRemove(name!),
    enabled: name !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const [removePackage, setRemovePackage] = useState(true);
  const apply = useMutation({
    mutationFn: () => applyRemove(name!, !removePackage),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["catalog"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
    },
  });
  useEffect(() => {
    if (name === null) apply.reset();
    setRemovePackage(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name]);
  const p = plan.data;
  return (
    <Confirm
      open={name !== null}
      onClose={onClose}
      title={p ? t("versions.dialogs.remove.titleOf", { version: p.version }) : t("versions.dialogs.remove.title")}
      description={apply.isSuccess ? t("versions.dialogs.remove.done") : t("versions.dialogs.remove.description")}
      confirm={t("versions.dialogs.remove.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p && !apply.isError}
      busy={apply.isPending}
      done={apply.isSuccess}
    >
      <Loading q={plan} what={t("versions.dialogs.remove.measuring")} />
      {p && !apply.isSuccess && (
        <div className="text-body">
          <p className="selectable text-mono break-all">{p.dir}</p>
          <p className="text-caption text-fg-2">
            {t("versions.dialogs.remove.size", { size: formatSize(p.bytes), files: formatNumber(p.files) })}
          </p>
          {p.only_build && (
            <p className="mt-2 text-caution">{t("versions.dialogs.remove.onlyBuild")}</p>
          )}
          {p.needed_by_composer && (
            <p className="mt-2 text-caution">{t("versions.dialogs.remove.composer")}</p>
          )}
          <PackageChoice bytes={p.package_bytes} remove={removePackage} onChange={setRemovePackage} />
        </div>
      )}
      {apply.isError && (
        <InfoBar status="error" title={t("versions.dialogs.remove.failed")} detail={String(apply.error)} />
      )}
      {apply.isSuccess && (
        <InfoBar status="ok" title={t("versions.dialogs.remove.moved")}>
          {p?.dir}
        </InfoBar>
      )}
    </Confirm>
  );
}

// ----------------------------------------------------------------- php.ini

export type IniRequest = { name: string; action: IniAction } | null;

function iniTitle(r: IniRequest) {
  if (!r) return "";
  const t = getT();
  const build = buildLabel(r.name);
  if (r.action.kind === "apply-profile") return t("versions.dialogs.ini.applyProfile", { build });
  if (r.action.kind === "override-reset")
    return t("versions.dialogs.ini.overrideReset", { build, item: itemText(r.action.item) });
  return t(r.action.on ? "versions.dialogs.ini.enable" : "versions.dialogs.ini.disable", { ext: r.action.ext, build });
}

/** The change of a build's override file (etc\php\overrides). */
export function OverrideChangeView({ c }: { c: OverrideChange }) {
  const t = useT();
  return (
    <div className="flex flex-col gap-1">
      <p className="text-body">
        {c.trashed ? t("versions.dialogs.ini.overrideTrashed") : t("versions.dialogs.ini.overrideKept")}
      </p>
      <p className="selectable text-caption text-mono break-all text-fg-2">{c.path}</p>
      <DiffView hunks={c.hunks} what={t("versions.dialogs.theFile")} />
    </div>
  );
}

/** Whether an IniEdit changes nothing (`IniEdit::is_noop`). */
export function editIsNoop(e: IniEdit) {
  return e.hunks.length === 0 && e.pecl.length === 0 && !e.override;
}

export function EditPlan({ e }: { e: IniEdit }) {
  const t = useT();
  return (
    <>
      <p className="selectable text-caption text-mono break-all text-fg-2">{e.ini}</p>
      <NotAppliedList items={e.not_applied} />
      <List
        title={t("versions.dialogs.ini.dropped")}
        items={[
          ...e.dropped.map(deviationText),
          ...e.dropped_extensions.map((x) => t("php.item.extension", { name: x })),
        ]}
        tone="warning"
      />
      <List
        title={t("versions.dialogs.ini.pecl")}
        items={e.pecl.map((x) => `php_${x.name}.dll (${x.name} ${x.version})`)}
      />
      <DiffView hunks={e.hunks} />
      {e.override && <OverrideChangeView c={e.override} />}
      <p className="text-caption text-fg-2">
        {e.override ? t("versions.dialogs.ini.backupOverride") : t("versions.dialogs.ini.backup")}
      </p>
    </>
  );
}

export function IniEditDialog({ req, onClose }: { req: IniRequest; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const plan = useQuery({
    queryKey: ["ini-plan", req],
    queryFn: () => planIniEdit(req!.name, req!.action),
    enabled: req !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: () => applyIniEdit(req!.name),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["extensions"] });
      qc.invalidateQueries({ queryKey: ["build-details"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
      qc.invalidateQueries({ queryKey: ["profile-matrix"] });
      qc.invalidateQueries({ queryKey: ["profile"] });
      qc.invalidateQueries({ queryKey: ["migration"] });
    },
  });
  useEffect(() => {
    if (req === null) apply.reset();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [req]);
  const e = plan.data;
  const noop = !!e && editIsNoop(e);
  const out = apply.data;
  return (
    <Confirm
      open={req !== null}
      onClose={onClose}
      title={iniTitle(req)}
      description={
        apply.isSuccess ? t("versions.dialogs.remove.done") : t("versions.dialogs.ini.description")
      }
      confirm={t("versions.dialogs.ini.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!e && !noop && !apply.isError}
      busy={apply.isPending}
      done={apply.isSuccess}
    >
      <Loading
        q={plan}
        what={
          req?.action.kind === "apply-profile"
            ? t("versions.dialogs.ini.generating")
            : t("versions.dialogs.planning")
        }
      />
      {e && !apply.isSuccess && (
        <>
          {noop && e.not_applied.length === 0 && (
            <InfoBar status="ok" title={t("versions.dialogs.ini.nothing")}>
              {t("versions.dialogs.ini.followsProfile")}
            </InfoBar>
          )}
          <EditPlan e={e} />
        </>
      )}
      {apply.isError && (
        <InfoBar status="error" title={t("versions.dialogs.ini.writeFailed")} detail={String(apply.error)} />
      )}
      {out &&
        (out.warnings.length === 0 ? (
          <InfoBar status="ok" title={t("versions.dialogs.ini.written")}>
            {t("versions.dialogs.ini.noWarnings")}
            {out.bak_file && (
              <>
                {" "}
                <Trans
                  text={t("versions.dialogs.ini.backupAt", { file: out.bak_file })}
                  components={{ code: CODE }}
                />
              </>
            )}
          </InfoBar>
        ) : (
          <InfoBar status="warning" title={t("versions.dialogs.ini.writtenWarnings")}>
            {out.warnings.join(" · ")}
            {out.bak_file && (
              <>
                {" "}
                <Trans
                  text={t("versions.dialogs.ini.previousAt", { file: out.bak_file })}
                  components={{ code: CODE }}
                />
              </>
            )}
          </InfoBar>
        ))}
    </Confirm>
  );
}
