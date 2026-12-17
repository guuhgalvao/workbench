// "Excluir projeto" (02/12/2026): what goes, each item with its box (all
// checked), and the name typed to confirm. The folder goes to the Recycle
// Bin (node_modules and vendor for good); a site takes its database only
// when it is a local database of Workbench (the rule of 02/12/2026), with
// a backup before. The job runs in the queue.
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { type DeleteOptions, type DeletePlan, planProjectDelete, startProjectDelete } from "./api";
import { formatBytes } from "../../lib/format";
import { getT, useT } from "../../lib/i18n";
import { InfoBar } from "../../components/Settings";
import { Confirm } from "../../components/VersionDialogs";
import { JobsGroup, useJobs } from "../../components/Downloads";

const ENGINE: Record<string, string> = { mysql: "MySQL", postgresql: "PostgreSQL" };

/** Why the database of the .env stays. */
function keptText(k: NonNullable<DeletePlan["databaseKept"]>): string {
  const t = getT();
  // Not kept at all: the file is inside the folder.
  if (k.reason === "sqlite-file") return t("projects.delete.kept.sqliteFile", { file: k.detail });
  const why = (() => {
    switch (k.reason) {
      case "app":
        return t("projects.delete.kept.app");
      case "remote":
        return t("projects.delete.kept.remote", { host: k.detail });
      case "other-port": {
        const [used, ours] = k.detail.split("|");
        return t("projects.delete.kept.otherPort", { used, ours });
      }
      case "system":
        return t("projects.delete.kept.system");
      case "shared":
        return t("projects.delete.kept.shared", { project: k.detail });
      case "engine":
        return t("projects.delete.kept.engine");
    }
  })();
  return t("projects.delete.kept.text", { label: k.label, why });
}

function Check({
  checked,
  onChange,
  children,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  children: React.ReactNode;
  disabled?: boolean;
}) {
  return (
    <label className={`flex items-start gap-2 text-body ${disabled ? "opacity-60" : ""}`}>
      <input
        type="checkbox"
        className="mt-1"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span>{children}</span>
    </label>
  );
}

const ALL: DeleteOptions = { database: true, backup: true, dbUser: true, siteConfig: true, logs: true };

export function DeleteProjectDialog({
  target,
  onClose,
}: {
  /** The folder and the name of the project; null: closed. */
  target: { folder: string; name: string } | null;
  onClose: () => void;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [typed, setTyped] = useState("");
  const [opts, setOpts] = useState<DeleteOptions>(ALL);
  const [password, setPassword] = useState("");
  const plan = useQuery({
    queryKey: ["project-delete-plan", target?.folder],
    queryFn: () => planProjectDelete(target!.folder),
    enabled: !!target,
    staleTime: 0,
    gcTime: 0,
  });
  const close = () => {
    setTyped("");
    setOpts(ALL);
    setPassword("");
    onClose();
  };
  const start = useMutation({
    mutationFn: () => startProjectDelete(target!.folder, opts, password || null),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["jobs"] });
      close();
    },
  });
  if (!target) return null;
  const p = plan.data;
  const set = (o: Partial<DeleteOptions>) => setOpts((x) => ({ ...x, ...o }));
  const db = p?.database ?? null;
  const dbGone = db?.exists === false;
  return (
    <Confirm
      open
      onClose={close}
      title={t("projects.delete.title", { name: target.name })}
      description={
        p
          ? t("projects.delete.description", { folder: p.folder, size: formatBytes(p.bytes) })
          : t("projects.delete.reading")
      }
      confirm={t("projects.delete.confirm")}
      onConfirm={() => start.mutate()}
      canConfirm={!!p && p.problems.length === 0 && typed === target.name}
      busy={start.isPending}
      done={false}
    >
      {plan.isError && (
        <InfoBar status="error" title={t("projects.delete.readFailed")} detail={String(plan.error)} />
      )}
      {p && p.problems.length > 0 && (
        <InfoBar status="error" title={t("projects.delete.blocked")}>
          {p.problems.join("; ")}.
        </InfoBar>
      )}
      {p && (
        <div className="flex flex-col gap-2">
          <Check checked disabled onChange={() => {}}>
            {t("projects.delete.folder")}
            {p.deps.length > 0 && (
              <span className="block text-caption text-fg-2">
                {t("projects.delete.deps", {
                  list: p.deps.map((d) => d.split("\\").pop()).join(t("projects.delete.and")),
                  size: formatBytes(p.depsBytes),
                })}
              </span>
            )}
          </Check>
          {db && (
            <>
              <Check checked={opts.database && !dbGone} disabled={dbGone} onChange={(v) => set({ database: v })}>
                {t("projects.delete.database", { engine: ENGINE[db.engine] ?? db.engine, name: db.name })}
                <span className="block text-caption text-fg-2">
                  {dbGone
                    ? t("projects.delete.dbGone")
                    : db.exists === null
                      ? t("projects.delete.dbUnknown")
                      : t("projects.delete.dbLocal")}
                </span>
              </Check>
              {opts.database && !dbGone && (
                <div className="flex flex-col gap-2 pl-6">
                  <Check checked={opts.backup} onChange={(v) => set({ backup: v })}>
                    {t("projects.delete.backup", { dir: `data\\backup\\${db.engine}` })}
                  </Check>
                  {!opts.backup && (
                    <InfoBar status="warning" title={t("projects.delete.noBackup")}>
                      {t("projects.delete.noBackupText")}
                    </InfoBar>
                  )}
                  {db.user && (
                    <Check checked={opts.dbUser} onChange={(v) => set({ dbUser: v })}>
                      {t("projects.delete.dbUser", { user: db.user })}
                    </Check>
                  )}
                  {db.userSharedWith && (
                    <p className="text-caption text-fg-2">
                      {t("projects.delete.dbUserShared", { project: db.userSharedWith })}
                    </p>
                  )}
                  {db.exists === null && (
                    <label className="flex flex-col gap-1 text-body">
                      {t("projects.delete.password", { user: db.engine === "mysql" ? "root" : "postgres" })}
                      <input
                        type="password"
                        className="textbox w-64"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                      />
                    </label>
                  )}
                </div>
              )}
            </>
          )}
          {p.databaseKept && <p className="text-caption text-fg-2">{keptText(p.databaseKept)}</p>}
          {p.site && (
            <Check checked={opts.siteConfig} onChange={(v) => set({ siteConfig: v })}>
              {t("projects.delete.site", { site: p.site })}
              <span className="block text-caption text-fg-2">
                {[
                  p.siteEntry ? t("projects.delete.siteEntry") : null,
                  p.siteFiles.length ? t("projects.delete.siteFiles", { count: p.siteFiles.length }) : null,
                ]
                  .filter(Boolean)
                  .join("; ") || t("projects.delete.nothingElse")}
                . {p.shared ? t("projects.delete.nginxShared") : t("projects.delete.nginx")}
              </span>
            </Check>
          )}
          {p.logs.length > 0 && (
            <Check checked={opts.logs} onChange={(v) => set({ logs: v })}>
              {t("projects.delete.logs", { count: p.logs.length })}
            </Check>
          )}
          <label className="flex flex-col gap-1 text-body">
            {t("projects.delete.type")}
            <input
              className="textbox w-80"
              value={typed}
              placeholder={target.name}
              spellCheck={false}
              onChange={(e) => setTyped(e.target.value)}
            />
          </label>
          {start.isError && (
            <InfoBar status="error" title={t("projects.delete.startFailed")} detail={String(start.error)} />
          )}
          <p className="text-caption text-fg-2">{t("projects.delete.progress")}</p>
        </div>
      )}
    </Confirm>
  );
}

/** The deletions in the queue; when one ends, the lists are read again. */
export function DeleteJobs() {
  const t = useT();
  const qc = useQueryClient();
  const jobs = useJobs().filter((j) => j.kind === "project-delete");
  const ended = jobs.filter((j) => j.status === "done" || j.status === "failed").length;
  useEffect(() => {
    for (const k of ["projects", "web", "databases", "shares", "new-projects"])
      qc.invalidateQueries({ queryKey: [k] });
  }, [ended, qc]);
  return <JobsGroup jobs={jobs} title={t("projects.delete.jobs")} />;
}
