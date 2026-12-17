// The SQLite files of the projects, a group of the screen "Bancos" (phase
// 21): one row per file, with the backup in sight and the rest in "…". The
// list reads only the headers; what changes a file goes to the queue.
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { Button } from "../../components/ui/button";
import { Expander, ExpanderRow, InfoBar, SettingsGroup } from "../../components/Settings";
import { MoreMenu, type MenuItem } from "../../components/settings/MoreMenu";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Confirm } from "../../components/VersionDialogs";
import { useJobs } from "../../components/Downloads";
import { useT } from "../../lib/i18n";
import { formatSize } from "../../lib/format";
import {
  getSqliteFiles,
  openFileFolder,
  openSqliteBackups,
  pickExportFile,
  pickSqliteSqlFile,
  startSqliteBackup,
  startSqliteExport,
  startSqliteImport,
  startSqliteWipe,
  type SqliteFile,
} from "./api";

const fileName = (f: SqliteFile) => f.path.split("\\").pop() ?? f.path;
/** The name proposed for an export: the project and the file, no extension. */
const exportName = (f: SqliteFile) => `${f.project}-${fileName(f).replace(/\.[^.]+$/, "")}`;

function BackupCheck({ checked, onChange, disabled }: { checked: boolean; onChange: (v: boolean) => void; disabled: boolean }) {
  const t = useT();
  return (
    <>
      <label className="flex items-center gap-2 text-body">
        <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
        {t("databases.sqlite.backupBefore")}
      </label>
      {!checked && (
        <InfoBar status="warning" title={t("databases.sqlite.noBackupTitle")}>
          {t("databases.sqlite.noBackupText")}
        </InfoBar>
      )}
    </>
  );
}

/** Empty or delete: the name of the file typed, the backup marked. */
function WipeDialog({
  target,
  installed,
  onClose,
  onConfirm,
}: {
  target: { file: SqliteFile; drop: boolean } | null;
  installed: boolean;
  onClose: () => void;
  onConfirm: (backup: boolean) => void;
}) {
  const t = useT();
  const [typed, setTyped] = useState("");
  const [backup, setBackup] = useState(true);
  const close = () => {
    setTyped("");
    setBackup(true);
    onClose();
  };
  if (!target) return null;
  const { file, drop } = target;
  const name = fileName(file);
  const values = { db: name, path: file.path };
  return (
    <Confirm
      open
      onClose={close}
      title={drop ? t("databases.sqlite.dropTitle", values) : t("databases.sqlite.emptyTitle", values)}
      description={drop ? t("databases.sqlite.dropText", values) : t("databases.sqlite.emptyText", values)}
      confirm={drop ? t("databases.wipe.drop") : t("databases.wipe.empty")}
      onConfirm={() => {
        onConfirm(backup && installed);
        close();
      }}
      canConfirm={typed === name}
      busy={false}
      done={false}
    >
      {/* Without sqlite3 there is no backup: only the delete, to the Recycle Bin. */}
      <BackupCheck checked={backup && installed} onChange={setBackup} disabled={!installed} />
      <label className="flex flex-col gap-1 text-body">
        {t("databases.sqlite.type")}
        <input className="textbox w-80" value={typed} placeholder={name} onChange={(e) => setTyped(e.target.value)} />
      </label>
      <p className="text-caption text-fg-2">{t("databases.queued")}</p>
    </Confirm>
  );
}

function ImportDialog({
  target,
  onClose,
  onConfirm,
}: {
  target: { file: SqliteFile; sql: string } | null;
  onClose: () => void;
  onConfirm: (backup: boolean) => void;
}) {
  const t = useT();
  const [backup, setBackup] = useState(true);
  const close = () => {
    setBackup(true);
    onClose();
  };
  if (!target) return null;
  const values = { db: fileName(target.file), file: target.sql };
  return (
    <Confirm
      open
      onClose={close}
      title={t("databases.sqlite.importTitle", values)}
      description={t("databases.sqlite.importText", values)}
      confirm={t("databases.import.confirm")}
      onConfirm={() => {
        onConfirm(backup);
        close();
      }}
      canConfirm
      busy={false}
      done={false}
    >
      <BackupCheck checked={backup} onChange={setBackup} disabled={false} />
      <p className="text-caption text-fg-2">{t("databases.queued")}</p>
    </Confirm>
  );
}

function FileRow({
  f,
  installed,
  onRun,
  onImport,
  onWipe,
}: {
  f: SqliteFile;
  installed: boolean;
  onRun: (action: () => Promise<unknown>) => void;
  onImport: () => void;
  onWipe: (drop: boolean) => void;
}) {
  const t = useT();
  const exportFile = () =>
    onRun(async () => {
      const out = await pickExportFile(exportName(f));
      if (out) await startSqliteExport(f.path, out);
    });
  const items: MenuItem[] = [
    { label: t("versions.tool.openFolder"), glyph: G.folder, onSelect: () => onRun(() => openFileFolder(f.path)) },
    { label: t("databases.engine.export"), glyph: G.download, disabled: !installed, onSelect: exportFile },
  ];
  // Outside its project it is only read.
  if (!f.outside) {
    items.push({ label: t("databases.engine.import"), glyph: G.upload, disabled: !installed, onSelect: onImport });
    if (!f.empty)
      items.push({ label: t("databases.engine.empty"), glyph: G.broom, danger: true, disabled: !installed, onSelect: () => onWipe(false) });
    items.push({ label: t("databases.engine.drop"), glyph: G.delete, danger: true, onSelect: () => onWipe(true) });
  }
  const details = [
    formatSize(f.size + f.walSize),
    f.fromEnv ? t("databases.sqlite.fromEnv") : null,
    f.relativeEnv ? t("databases.sqlite.relativeEnv") : null,
    f.empty ? t("databases.sqlite.empty") : null,
    f.inUse ? t("databases.sqlite.inUse") : null,
    f.outside ? t("databases.sqlite.outside") : null,
  ];
  return (
    <ExpanderRow
      title={
        <span className="selectable break-all">
          {f.project} <span className="text-fg-2">· {f.relative}</span>
        </span>
      }
      description={details.filter(Boolean).join(" · ")}
    >
      <Button disabled={!installed} onClick={() => onRun(() => startSqliteBackup(f.path))}>
        {t("databases.sqlite.backup")}
      </Button>
      <MoreMenu items={items} />
    </ExpanderRow>
  );
}

export function SqliteGroup({ onOpen }: { onOpen: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ["sqlite"], queryFn: getSqliteFiles, refetchInterval: 30_000 });
  const finished = useJobs()
    .filter((j) => j.tool === "sqlite" && j.status === "done")
    .map((j) => j.id)
    .join(",");
  useEffect(() => {
    if (finished) qc.invalidateQueries({ queryKey: ["sqlite"] });
  }, [finished, qc]);
  const act = useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => qc.invalidateQueries({ queryKey: ["jobs"] }),
  });
  const [importing, setImporting] = useState<{ file: SqliteFile; sql: string } | null>(null);
  const [wiping, setWiping] = useState<{ file: SqliteFile; drop: boolean } | null>(null);
  const d = q.data;
  const total = d?.files.reduce((s, f) => s + f.size + f.walSize, 0) ?? 0;

  return (
    <SettingsGroup title="SQLite">
      {q.isError && <InfoBar status="error" title={t("databases.page.readFailed")} detail={String(q.error)} />}
      {act.isError && <InfoBar status="error" title={t("databases.failed")} detail={String(act.error)} />}
      {d && (
        <Expander
          icon={<FluentIcon glyph={G.disk} size={20} />}
          title={t("databases.sqlite.title")}
          description={
            d.files.length === 0
              ? t("databases.sqlite.none")
              : t("databases.sqlite.summary", { count: d.files.length, size: formatSize(total) })
          }
          actions={!d.installed ? <Button onClick={onOpen}>{t("databases.sqlite.install")}</Button> : undefined}
        >
          {!d.installed && <ExpanderRow description={t("databases.sqlite.needsTool")} />}
          {d.files.map((f) => (
            <FileRow
              key={f.path}
              f={f}
              installed={d.installed}
              onRun={(action) => act.mutate(action)}
              onImport={() =>
                act.mutate(async () => {
                  const sql = await pickSqliteSqlFile();
                  if (sql) setImporting({ file: f, sql });
                })
              }
              onWipe={(drop) => setWiping({ file: f, drop })}
            />
          ))}
          <ExpanderRow
            title={d.lastBackup ? t("databases.sqlite.lastBackup", { name: d.lastBackup }) : t("databases.sqlite.noBackup")}
            description={t("databases.sqlite.backupsDescription")}
          >
            <Button disabled={d.backups === 0} onClick={() => act.mutate(openSqliteBackups)}>
              <FluentIcon glyph={G.folder} />
              {t("versions.tool.openFolder")}
            </Button>
          </ExpanderRow>
        </Expander>
      )}
      <ImportDialog
        target={importing}
        onClose={() => setImporting(null)}
        onConfirm={(backup) => {
          const target = importing!;
          act.mutate(() => startSqliteImport(target.file.path, target.sql, backup));
        }}
      />
      <WipeDialog
        target={wiping}
        installed={d?.installed ?? false}
        onClose={() => setWiping(null)}
        onConfirm={(backup) => {
          const target = wiping!;
          act.mutate(() => startSqliteWipe(target.file.path, target.drop, backup));
        }}
      />
    </SettingsGroup>
  );
}
