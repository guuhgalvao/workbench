// What importing a file would do: the parts, the versions, the diffs, the
// conflicts (kept as they are here unless marked) and what is left out.
import { useState } from "react";
import { keepPreviousData, useMutation, useQuery } from "@tanstack/react-query";

import { ConfirmDialog } from "../../components/ConfirmDialog";
import { InfoBar } from "../../components/Settings";
import { LoadingState } from "../../components/settings/LoadingState";
import { DiffView } from "../../components/VersionDialogs";
import { useT } from "../../lib/i18n";
import { PasswordField, useDatabasePassword } from "../setup/PasswordField";
import { PARTS, planImport, startImport, type ImportPlan, type Part } from "./api";
import { conflictText, noteText, refusalText } from "./text";

function changes(plan: ImportPlan) {
  return (
    plan.files.length > 0 ||
    plan.overrides.length > 0 ||
    plan.tools.some((s) => s.action === "install" || s.activate) ||
    plan.integration.userPath ||
    plan.integration.autostart
  );
}

export function ImportDialog({ file, onClose, onStarted }: { file: string; onClose: () => void; onStarted: () => void }) {
  const t = useT();
  const [parts, setParts] = useState<Set<Part>>(new Set(PARTS));
  const [replace, setReplace] = useState<Set<string>>(new Set());
  const chosen = PARTS.filter((p) => parts.has(p));
  const plan = useQuery({
    queryKey: ["import-plan", file, chosen, [...replace].sort()],
    queryFn: () => planImport(file, chosen, [...replace]),
    enabled: chosen.length > 0,
    placeholderData: keepPreviousData,
    gcTime: 0,
    retry: false,
  });
  const data0 = chosen.length > 0 ? plan.data : undefined;
  // MySQL or PostgreSQL without data: made with the password of the
  // databases, as "Começar do zero" does.
  const needsPassword = (data0?.databases.length ?? 0) > 0;
  const pw = useDatabasePassword(needsPassword);
  const start = useMutation({
    mutationFn: (check: number) => startImport(check, needsPassword ? pw.value : null),
    onSuccess: () => {
      onStarted();
      onClose();
    },
  });
  const flip = <T,>(set: Set<T>, value: T) => {
    const next = new Set(set);
    if (!next.delete(value)) next.add(value);
    return next;
  };
  const data = data0;
  const refused = plan.error ? refusalText(plan.error) : null;
  const action = { install: "transfer.import.install", keep: "transfer.import.keep", skip: "transfer.import.skip" } as const;

  return (
    <ConfirmDialog
      open
      onClose={onClose}
      title={t("transfer.import.title")}
      description={<span className="selectable break-all">{file}</span>}
      confirm={t("transfer.import.confirm")}
      onConfirm={() => start.mutate(data!.check)}
      canConfirm={!!data && changes(data) && !plan.isFetching && !plan.error && pw.ok}
      busy={start.isPending}
      width="max-w-[720px]"
    >
      {!refused && (
        <div className="flex flex-wrap gap-x-4 gap-y-1">
          {PARTS.map((p) => (
            <label key={p} className="flex items-center gap-2 text-body">
              <input type="checkbox" checked={parts.has(p)} onChange={() => setParts(flip(parts, p))} />
              {t(`transfer.parts.${p}`)}
            </label>
          ))}
        </div>
      )}
      {plan.isFetching && <LoadingState />}
      {refused && <InfoBar status="error" title={refused.title} detail={refused.detail} />}
      {start.isError && (
        <InfoBar status="error" title={t("transfer.import.failed")} detail={String(start.error)} />
      )}
      {data && !refused && (
        <div className="scroll flex max-h-[420px] flex-col gap-3 overflow-auto">
          {!changes(data) && <p className="text-body text-fg-2">{t("transfer.import.nothing")}</p>}
          {data.tools.length > 0 && (
            <ul className="flex flex-col text-body">
              {data.tools.map((s) => (
                <li key={`${s.item}-${s.asked}`}>
                  {t(`setup.items.${s.item}`)} {s.version ?? s.asked} · {t(action[s.action])}
                  {s.activate && ` · ${t("transfer.import.activate")}`}
                </li>
              ))}
            </ul>
          )}
          {data.conflicts.length > 0 && (
            <div className="flex flex-col gap-1">
              <p className="text-body-strong">{t("transfer.import.conflicts")}</p>
              {data.conflicts.map((c) => (
                <label key={c.id} className="flex items-start gap-2 text-body">
                  <input
                    type="checkbox"
                    className="mt-1"
                    checked={replace.has(c.id)}
                    onChange={() => setReplace(flip(replace, c.id))}
                  />
                  <span className="min-w-0 break-all">
                    <span className="block">{conflictText(c.id)}</span>
                    <span className="block text-caption text-fg-2">
                      {t("transfer.import.here", { here: c.here, there: c.there })}
                    </span>
                  </span>
                </label>
              ))}
            </div>
          )}
          {[
            ...data.files,
            ...data.overrides.map((o) => ({ name: `${o.build}.json`, hunks: o.hunks })),
          ].map((f) => (
            <div key={f.name} className="flex flex-col gap-1">
              <p className="text-caption text-fg-2">{f.name}</p>
              <DiffView hunks={f.hunks} what={f.name} />
            </div>
          ))}
          {data.integration.userPath && <p className="text-body">{t("transfer.import.userPath")}</p>}
          {data.integration.autostart && <p className="text-body">{t("transfer.import.autostart")}</p>}
          {data.notes.map((n) => (
            <InfoBar key={`${n.code}-${n.subject}`} status="info" title={noteText(n)} />
          ))}
        </div>
      )}
      {data && !refused && needsPassword && (
        <>
          <p className="text-body">
            {t("transfer.import.databases", {
              names: data.databases.map((i) => t(`setup.items.${i}`)).join(", "),
            })}
          </p>
          <PasswordField p={pw} />
        </>
      )}
    </ConfirmDialog>
  );
}
