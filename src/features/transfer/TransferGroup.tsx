// Settings > Export and import (phase 23).
import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";

import { ConfirmDialog } from "../../components/ConfirmDialog";
import { useJobs } from "../../components/Downloads";
import { G, FluentIcon } from "../../components/FluentIcon";
import { InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { LoadingState } from "../../components/settings/LoadingState";
import { useT } from "../../lib/i18n";
import { stagePercent, stageText } from "../../lib/stages";
import { getExport, pickImportFile, saveExport } from "./api";
import { ImportDialog } from "./ImportDialog";
import { leftOutText } from "./text";
import type { Item } from "../setup/api";

/** The job of the last import: running, failed or done. */
export function ImportStatus() {
  const t = useT();
  const job = useJobs()
    .filter((j) => j.kind === "import")
    .at(-1);
  if (!job) return null;
  if (job.status === "queued" || job.status === "running")
    return (
      <SettingsCard title={t("transfer.job.running")} description={stageText(job.stage, "project")}>
        <progress className="w-40" max={100} value={stagePercent(job.stage) ?? undefined} />
      </SettingsCard>
    );
  if (job.status === "failed")
    return <InfoBar status="error" title={t("transfer.import.failed")} detail={job.message} />;
  if (job.status === "cancelled") return <InfoBar status="warning" title={t("transfer.job.cancelled")} />;
  const problem = job.outcome?.final_problem;
  return (
    <InfoBar
      status={problem ? "warning" : "ok"}
      title={t(problem ? "transfer.job.partly" : "transfer.job.done")}
      detail={problem ?? undefined}
    >
      {t("transfer.job.next")}
    </InfoBar>
  );
}

function ExportDialog({ onClose }: { onClose: () => void }) {
  const t = useT();
  const view = useQuery({ queryKey: ["export"], queryFn: getExport, gcTime: 0, retry: false });
  const save = useMutation({ mutationFn: saveExport });
  const data = view.data;
  const error = view.error ?? save.error;
  return (
    <ConfirmDialog
      open
      onClose={onClose}
      title={t("transfer.export.title")}
      description={t("transfer.export.description")}
      confirm={t("transfer.export.confirm")}
      onConfirm={() => save.mutate()}
      canConfirm={!!data}
      busy={save.isPending}
      done={!!save.data}
    >
      {view.isPending && <LoadingState />}
      {data && (
        <div className="flex flex-col gap-2 text-body">
          <ul>
            {Object.entries(data.tools).map(([item, versions]) => (
              <li key={item}>
                {t(`setup.items.${item as Item}`)} {versions.join(", ")}
              </li>
            ))}
            <li>{t("transfer.export.sites", { count: data.sites })}</li>
            <li>{t("transfer.export.overrides", { count: data.overrides })}</li>
          </ul>
          <p className="text-body-strong">{t("transfer.export.leftOut")}</p>
          <ul className="text-fg-2">
            {data.leftOut.map((l) => (
              <li key={l.kind}>{leftOutText(l)}</li>
            ))}
          </ul>
        </div>
      )}
      {save.data && <InfoBar status="ok" title={t("transfer.export.written")} detail={save.data} />}
      {error && <InfoBar status="error" title={t("transfer.export.failed")} detail={String(error)} />}
    </ConfirmDialog>
  );
}

export function TransferGroup() {
  const t = useT();
  const [exporting, setExporting] = useState(false);
  const [file, setFile] = useState<string | null>(null);
  const pick = useMutation({ mutationFn: pickImportFile, onSuccess: setFile });
  return (
    <SettingsGroup title={t("transfer.group")}>
      <SettingsCard
        icon={<FluentIcon glyph={G.upload} size={20} />}
        title={t("transfer.export.title")}
        description={t("transfer.export.card")}
      >
        <Button onClick={() => setExporting(true)}>{t("transfer.export.button")}</Button>
      </SettingsCard>
      <SettingsCard
        icon={<FluentIcon glyph={G.download} size={20} />}
        title={t("transfer.import.title")}
        description={t("transfer.import.card")}
      >
        <Button onClick={() => pick.mutate()}>{t("transfer.import.button")}</Button>
      </SettingsCard>
      <ImportStatus />
      {exporting && <ExportDialog onClose={() => setExporting(false)} />}
      {file && <ImportDialog file={file} onClose={() => setFile(null)} onStarted={() => {}} />}
    </SettingsGroup>
  );
}
