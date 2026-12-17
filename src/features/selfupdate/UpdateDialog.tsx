// The confirmation of an update of Workbench (or of going back), and "what is
// new". The notes come from GitHub: shown as text, never as HTML.
import { useMutation, useQuery } from "@tanstack/react-query";

import { ConfirmDialog } from "../../components/ConfirmDialog";
import { InfoBar } from "../../components/Settings";
import { formatDate, formatSize } from "../../lib/format";
import { useT } from "../../lib/i18n";
import { applySelfUpdate, planSelfUpdate, rollbackSelfUpdate } from "./api";

/** The headings and the items of the notes, the only Markdown they use. */
function NoteLine({ line }: { line: string }) {
  const heading = /^#{1,6}\s+(.*)$/.exec(line);
  if (heading) return <div className="mt-1 text-body-strong first:mt-0">{heading[1]}</div>;
  if (!line.trim()) return <div className="h-1.5" />;
  return <div>{line.replace(/^(\s*)[-*]\s+/, "$1• ")}</div>;
}

function Notes({ text }: { text: string }) {
  const t = useT();
  if (!text.trim()) return null;
  return (
    <section className="mt-3 flex flex-col gap-1">
      <h3 className="text-body-strong">{t("settings.update.notes")}</h3>
      <div className="selectable max-h-64 overflow-auto rounded-control border border-card-stroke bg-card px-3 py-2 text-caption break-words whitespace-pre-wrap">
        {text
          .trim()
          .split(/\r?\n/)
          .map((line, i) => (
            <NoteLine key={i} line={line} />
          ))}
      </div>
    </section>
  );
}

/** `version`: the release; `null`: going back; `undefined`: closed. */
export function UpdateDialog({ version, onClose }: { version: string | null | undefined; onClose: () => void }) {
  const t = useT();
  const open = version !== undefined;
  const plan = useQuery({
    queryKey: ["self-update-plan", version],
    queryFn: () => planSelfUpdate(version ?? null),
    enabled: open,
    gcTime: 0,
    staleTime: 0,
  });
  const apply = useMutation({
    mutationFn: () => (version ? applySelfUpdate(version) : rollbackSelfUpdate()),
    onSuccess: onClose,
  });
  const p = plan.data;
  const close = () => {
    apply.reset();
    onClose();
  };
  return (
    <ConfirmDialog
      open={open}
      onClose={close}
      title={
        version === null
          ? t("settings.update.dialog.rollbackTitle", { version: p?.to ?? "…" })
          : t("settings.update.dialog.title", { version: version ?? "" })
      }
      description={t("settings.update.dialog.description")}
      confirm={version === null ? t("settings.update.dialog.rollback") : t("settings.update.dialog.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p && !p.queueBusy}
      busy={apply.isPending}
    >
      {p && (
        <>
          <dl className="mt-3 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-body">
            <dt className="text-fg-2">{t("settings.update.dialog.from")}</dt>
            <dd>{p.from}</dd>
            <dt className="text-fg-2">{t("settings.update.dialog.to")}</dt>
            <dd>
              {p.to}
              {p.date && <span className="text-fg-2"> · {formatDate(`${p.date}T12:00:00`)}</span>}
              {p.size !== null && <span className="text-fg-2"> · {formatSize(p.size)}</span>}
            </dd>
            {p.services.length > 0 && (
              <>
                <dt className="text-fg-2">{t("settings.update.dialog.services")}</dt>
                <dd>{p.services.join(", ")}</dd>
              </>
            )}
          </dl>
          {p.shares > 0 && (
            <div className="mt-3">
              <InfoBar status="warning" title={t("settings.update.dialog.shares", { count: p.shares })} />
            </div>
          )}
          {p.queueBusy && (
            <div className="mt-3">
              <InfoBar status="warning" title={t("settings.update.dialog.queueBusy")} />
            </div>
          )}
          <Notes text={p.notes} />
        </>
      )}
      {(plan.isError || apply.isError) && (
        <div className="mt-3">
          <InfoBar status="error" title={t("settings.update.failed")} detail={String(apply.error ?? plan.error)} />
        </div>
      )}
    </ConfirmDialog>
  );
}

/** "O que há de novo", after an update. */
export function NewsDialog({ open, onClose, version, notes }: { open: boolean; onClose: () => void; version: string; notes: string }) {
  const t = useT();
  return (
    <ConfirmDialog open={open} onClose={onClose} title={t("settings.update.newsTitle", { version })}>
      <Notes text={notes} />
    </ConfirmDialog>
  );
}
