// MySQL screen (phase 8): the service, the data (data\mysql\8.4), the copy from
// Laragon, backups and the comparison of inventories, the root password
// (asked, or remembered with the DPAPI of Windows), and the versions.
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { getState } from "../../lib/api";
import {
  applyMysqlInit,
  applyMysqlMigrate,
  type BackupView,
  getMysqlInfo,
  mysqlBackup,
  mysqlCompare,
  mysqlForgetPassword,
  type MysqlInfo,
  mysqlRememberPassword,
  mysqlSetRootPassword,
  onMigrateProgress,
  openMysqlConfig,
  openMysqlTerminal,
  planMysqlMigrate,
} from "./api";
import { formatNumber, formatSize } from "../../lib/format";
import { useT } from "../../lib/i18n";
import { FluentIcon, G } from "../../components/FluentIcon";
import { InfoBar, PageHeader, SettingsCard, SettingsGroup } from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { scrollToSection } from "../../lib/navigation";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { JobsGroup, ProgressBar, useJobs } from "../../components/Downloads";
import {
  AvailableTool,
  ToolIntegration,
  ToolPending,
  ToolVersions,
  useCatalog,
  versionsTitle,
} from "../../components/ToolParts";
import { Confirm, List, Loading } from "../../components/VersionDialogs";
import { ServiceCard, useServices } from "../../components/ServiceCard";

/** The superuser of each server, as the password texts name it. */
export const SUPER = { mysql: "root", postgresql: "postgres" } as const;
export const SERVER = { mysql: "MySQL", postgresql: "PostgreSQL" } as const;
export type Engine = keyof typeof SUPER;

// ------------------------------------------------------------- password

export function PasswordField({
  label,
  value,
  onChange,
  autoFocus,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  autoFocus?: boolean;
}) {
  return (
    <label className="flex flex-col gap-1 text-body">
      {label}
      <input
        type="password"
        className="textbox w-72"
        autoComplete="off"
        autoFocus={autoFocus}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  );
}

/** Asks the superuser password when none is remembered (an empty one means none). */
export function PasswordAsk({
  remembered,
  value,
  onChange,
  remember,
  onRemember,
  engine = "mysql",
  label,
}: {
  remembered: boolean;
  value: string | null;
  onChange: (v: string | null) => void;
  remember: boolean;
  onRemember: (v: boolean) => void;
  engine?: Engine;
  label?: string;
}) {
  const t = useT();
  if (remembered && value === null)
    return (
      <p className="text-body text-fg-2">
        {t("databases.password.useRemembered", { user: SUPER[engine] })}{" "}
        <button type="button" className="text-accent-fg underline" onClick={() => onChange("")}>
          {t("databases.password.typeOther")}
        </button>
      </p>
    );
  return (
    <div className="flex flex-col gap-2">
      <PasswordField
        label={label ?? t("databases.password.label", { user: SUPER[engine], server: SERVER[engine] })}
        value={value ?? ""}
        onChange={onChange}
        autoFocus
      />
      <label className="flex items-center gap-2 text-body text-fg-2">
        <input type="checkbox" checked={remember} onChange={(e) => onRemember(e.target.checked)} />
        {t("databases.password.remember")}
      </label>
    </div>
  );
}

// ------------------------------------------------------------- migrate

function MigrateDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const plan = useQuery({
    queryKey: ["mysql-migrate-plan"],
    queryFn: () => planMysqlMigrate(null),
    enabled: open,
    gcTime: 0,
  });
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  useEffect(() => {
    if (!open) return;
    const off = onMigrateProgress(setProgress);
    return () => {
      off.then((f) => f());
    };
  }, [open]);
  const copy = useMutation({
    mutationFn: () => {
      // A new copy starts from zero, not from where the last one ended.
      setProgress(null);
      return applyMysqlMigrate(null);
    },
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["mysql-info"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
    },
  });
  const p = plan.data;
  const versions = p
    ? {
        count: p.files,
        size: formatSize(p.bytes),
        free: formatSize(p.freeBytes),
        from: p.sourceVersion ?? "?",
        to: p.targetVersion ?? "?",
      }
    : null;
  return (
    <Confirm
      open={open}
      onClose={onClose}
      title={t("databases.mysql.migrate.title")}
      description={t("databases.mysql.migrate.description")}
      confirm={t("databases.mysql.migrate.confirm")}
      onConfirm={() => copy.mutate()}
      canConfirm={!!p && p.problems.length === 0}
      busy={copy.isPending}
      done={copy.isSuccess}
    >
      <Loading q={plan} what={t("databases.mysql.migrate.checking")} />
      {p && versions && (
        <div className="flex flex-col gap-2 text-body">
          <p className="selectable text-mono break-all">
            {p.source} → {p.dest}
          </p>
          <p className="text-fg-2">
            {p.sourceVersion !== p.targetVersion
              ? t("databases.mysql.migrate.summaryUpgrade", versions)
              : t("databases.mysql.migrate.summary", versions)}
          </p>
          <p className="flex items-center gap-2">
            <StatusIcon status={p.shutdown.clean ? "ok" : "error"} size={12} />
            {p.shutdown.clean ? t("databases.mysql.migrate.clean") : t("databases.mysql.migrate.notClean")}
          </p>
          <List title={t("databases.mysql.migrate.problems")} items={p.problems} tone="warning" />
        </div>
      )}
      {copy.isPending && <ProgressBar value={progress && progress.total ? (progress.done * 100) / progress.total : null} />}
      {copy.isError && (
        <InfoBar status="error" title={t("databases.mysql.migrate.failed")} detail={String(copy.error)} />
      )}
      {copy.isSuccess && (
        <InfoBar status="ok" title={t("databases.mysql.migrate.done", { count: copy.data.files })}>
          {t("databases.mysql.migrate.next")}
        </InfoBar>
      )}
    </Confirm>
  );
}

// ------------------------------------------------------------- backup and compare

function BackupDialog({
  open,
  onClose,
  info,
}: {
  open: boolean;
  onClose: () => void;
  info: MysqlInfo;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [pw, setPw] = useState<string | null>(null);
  const [remember, setRemember] = useState(false);
  const run = useMutation({
    mutationFn: () => mysqlBackup(pw, remember),
    onSettled: () => qc.invalidateQueries({ queryKey: ["mysql-info"] }),
  });
  return (
    <Confirm
      open={open}
      onClose={() => {
        setPw(null);
        run.reset();
        onClose();
      }}
      title={t("databases.mysql.backup.title")}
      description={t("databases.mysql.backup.description")}
      confirm={t("databases.mysql.backup.confirm")}
      onConfirm={() => run.mutate()}
      canConfirm
      busy={run.isPending}
      done={run.isSuccess}
    >
      {!run.isSuccess && (
        <PasswordAsk
          remembered={info.passwordRemembered}
          value={pw}
          onChange={setPw}
          remember={remember}
          onRemember={setRemember}
        />
      )}
      {run.isError && <InfoBar status="error" title={t("databases.backup.failed")} detail={String(run.error)} />}
      {run.isSuccess && (
        <InfoBar
          status="ok"
          title={t("databases.backup.done", { count: run.data.dumps.length, dir: run.data.dir })}
        />
      )}
    </Confirm>
  );
}

function CompareDialog({
  before,
  onClose,
  info,
}: {
  before: BackupView | null;
  onClose: () => void;
  info: MysqlInfo;
}) {
  const t = useT();
  const [pw, setPw] = useState<string | null>(null);
  const run = useMutation({
    mutationFn: () => mysqlCompare(`${before!.dir}\\inventory.json`, pw),
  });
  const [cmp, saved] = run.data ?? [null, null];
  return (
    <Confirm
      open={!!before}
      onClose={() => {
        setPw(null);
        run.reset();
        onClose();
      }}
      title={t("databases.mysql.compare.title")}
      description={t("databases.mysql.compare.description", { name: before?.name ?? "" })}
      confirm={t("databases.mysql.compare.confirm")}
      onConfirm={() => run.mutate()}
      canConfirm
      busy={run.isPending}
      done={run.isSuccess}
    >
      {!run.isSuccess && (
        <PasswordAsk
          remembered={info.passwordRemembered}
          value={pw}
          onChange={setPw}
          remember={false}
          onRemember={() => {}}
        />
      )}
      {run.isPending && <p className="text-body text-fg-2">{t("databases.compare.reading")}</p>}
      {run.isError && <InfoBar status="error" title={t("databases.compare.failed")} detail={String(run.error)} />}
      {cmp &&
        (cmp.differences.length === 0 ? (
          <InfoBar status="ok" title={t("databases.compare.same")}>
            {t("databases.mysql.compare.sameText", {
              schemas: cmp.schemas,
              tables: cmp.tables,
              rows: formatNumber(cmp.rows),
            })}
          </InfoBar>
        ) : (
          <List
            title={t("databases.compare.differences", { count: cmp.differences.length })}
            items={cmp.differences}
            tone="warning"
          />
        ))}
      {cmp && <List title={t("databases.compare.notes")} items={cmp.notes} />}
      {saved && (
        <p className="selectable text-caption text-fg-2 break-all">{t("databases.compare.saved", { path: saved })}</p>
      )}
    </Confirm>
  );
}

// ------------------------------------------------------------- root password

function RootPasswordDialog({
  mode,
  onClose,
  info,
}: {
  mode: "remember" | "change" | null;
  onClose: () => void;
  info: MysqlInfo;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [current, setCurrent] = useState<string | null>(null);
  const [next, setNext] = useState("");
  const [again, setAgain] = useState("");
  const [remember, setRemember] = useState(true);
  const run = useMutation({
    mutationFn: () =>
      mode === "remember" ? mysqlRememberPassword(next) : mysqlSetRootPassword(current, next, remember),
    onSettled: () => qc.invalidateQueries({ queryKey: ["mysql-info"] }),
  });
  const close = () => {
    setCurrent(null);
    setNext("");
    setAgain("");
    run.reset();
    onClose();
  };
  const ok = mode === "remember" ? next.length > 0 : next.length > 0 && next === again;
  return (
    <Confirm
      open={mode !== null}
      onClose={close}
      title={mode === "remember" ? t("databases.mysql.password.rememberTitle") : t("databases.mysql.password.changeTitle")}
      description={
        mode === "remember"
          ? t("databases.mysql.password.rememberDescription")
          : t("databases.mysql.password.changeDescription")
      }
      confirm={mode === "remember" ? t("databases.password.rememberAction") : t("databases.password.changeAction")}
      onConfirm={() => run.mutate()}
      canConfirm={ok}
      busy={run.isPending}
      done={run.isSuccess}
    >
      {!run.isSuccess && (
        <div className="flex flex-col gap-3">
          {mode === "change" && (
            <PasswordAsk
              remembered={info.passwordRemembered}
              value={current}
              onChange={setCurrent}
              remember={false}
              onRemember={() => {}}
            />
          )}
          <PasswordField
            label={
              mode === "remember"
                ? t("databases.password.of", { user: SUPER.mysql })
                : t("databases.password.new")
            }
            value={next}
            onChange={setNext}
            autoFocus={mode === "remember"}
          />
          {mode === "change" && (
            <>
              <PasswordField label={t("databases.password.newAgain")} value={again} onChange={setAgain} />
              {again && next !== again && <p className="text-caption text-caution">{t("databases.password.differ")}</p>}
              <label className="flex items-center gap-2 text-body text-fg-2">
                <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
                {t("databases.password.rememberNew")}
              </label>
            </>
          )}
        </div>
      )}
      {run.isError && <InfoBar status="error" title={t("databases.failed")} detail={String(run.error)} />}
      {run.isSuccess && (
        <InfoBar
          status="ok"
          title={mode === "remember" ? t("databases.password.kept") : t("databases.password.changed")}
        />
      )}
    </Confirm>
  );
}

// ------------------------------------------------------------- page

export function MysqlPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const info = useQuery({ queryKey: ["mysql-info"], queryFn: getMysqlInfo, refetchInterval: 10_000 });
  const svc = useServices();
  const catalog = useCatalog("mysql");
  const jobs = useJobs().filter((j) => j.tool === "mysql");
  const [migrate, setMigrate] = useState(false);
  const [backup, setBackup] = useState(false);
  const [compare, setCompare] = useState<BackupView | null>(null);
  const [pwMode, setPwMode] = useState<"remember" | "change" | null>(null);
  const act = useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => qc.invalidateQueries({ queryKey: ["mysql-info"] }),
  });

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;
  const s = state.data;
  const m = info.data;
  const service = svc.data?.services.find((x) => x.key === "mysql");
  const running = service?.state === "running";
  const installed = s.mysql.versions.length > 0;
  return (
    <>
      <PageHeader
        subtitle={
          s.mysql.active ? (
            <>
              MySQL {s.mysql.active}
              {m && (
                <span className="text-fg-3">
                  {" "}
                  · {t("databases.mysql.listen", { port: m.port })}
                </span>
              )}
            </>
          ) : (
            (s.mysql.activeProblem ?? t("databases.mysql.none"))
          )
        }
        commands={
          installed && (
            <CommandBar
              primary={[
                {
                  label: t("versions.tool.terminalBtn"),
                  glyph: G.terminal,
                  disabled: !running,
                  title: t("databases.mysql.terminalTitle"),
                  onClick: () => act.mutate(openMysqlTerminal),
                },
                {
                  label: t("versions.tool.installVersion"),
                  glyph: G.download,
                  onClick: () => scrollToSection(t("versions.available.title")),
                },
              ]}
            />
          )
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {act.isError && <InfoBar status="error" title={t("databases.failed")} detail={String(act.error)} />}
        {m && m.foreign.length > 0 && (
          <InfoBar status="warning" title={t("databases.mysql.foreignTitle")}>
            {t("databases.mysql.foreign", { list: m.foreign.join("; ") })}
          </InfoBar>
        )}
        {installed && service && (
          <SettingsGroup>
            <ServiceCard s={service} autostart={!!svc.data?.autostart.mysql} />
          </SettingsGroup>
        )}

        {m && installed && (
          <SettingsGroup title={t("databases.mysql.data.title")}>
            {!m.data.exists && (
              <InfoBar status="info" title={t("databases.mysql.data.emptyTitle")}>
                {t("databases.mysql.data.empty")}
              </InfoBar>
            )}
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("databases.mysql.data.folder")}
              description={
                <span className="selectable text-mono break-all">
                  {m.data.dir}
                  {m.data.version && ` · ${t("databases.mysql.data.usedBy", { version: m.data.version })}`}
                </span>
              }
            >
              {!m.data.exists && m.laragonData && (
                <Button variant="accent" onClick={() => setMigrate(true)}>
                  {t("databases.mysql.data.copy")}
                </Button>
              )}
              {!m.data.exists && (
                <Button disabled={act.isPending} onClick={() => act.mutate(applyMysqlInit)}>
                  {t("databases.mysql.data.init")}
                </Button>
              )}
            </SettingsCard>
            {m.data.exists && m.laragonStartsMysql && (
              <InfoBar status="info" title={t("databases.mysql.data.laragonTitle")}>
                {t("databases.mysql.data.laragon")}
              </InfoBar>
            )}
            <SettingsCard
              icon={<FluentIcon glyph={G.settings} size={20} />}
              title="my.ini"
              description={
                <span className="selectable text-mono break-all">
                  {m.ini}
                  {!m.iniExists && ` · ${t("databases.mysql.data.iniLater")}`}
                  {m.iniOutdated && ` · ${t("databases.mysql.data.iniOutdated")}`}
                </span>
              }
            >
              {m.iniExists && (
                <Button onClick={() => act.mutate(openMysqlConfig)}>
                  <FluentIcon glyph={G.edit} />
                  {t("databases.open")}
                </Button>
              )}
            </SettingsCard>
          </SettingsGroup>
        )}

        {m && installed && m.data.exists && (
          <SettingsGroup title={t("databases.mysql.password.title")}>
            <SettingsCard
              icon={<FluentIcon glyph={G.plug} size={20} />}
              title={m.passwordRemembered ? t("databases.password.isKept") : t("databases.password.isAsked")}
              description={t("databases.password.why")}
            >
              {m.passwordRemembered ? (
                <Button onClick={() => act.mutate(mysqlForgetPassword)}>{t("databases.password.forget")}</Button>
              ) : (
                <Button disabled={!running} onClick={() => setPwMode("remember")}>
                  {t("databases.password.rememberMenu")}
                </Button>
              )}
              <Button disabled={!running} onClick={() => setPwMode("change")}>
                {t("databases.password.changeMenu")}
              </Button>
            </SettingsCard>
          </SettingsGroup>
        )}

        {m && installed && m.data.exists && (
          <SettingsGroup title={t("databases.backups.title")}>
            <SettingsCard
              icon={<FluentIcon glyph={G.download} size={20} />}
              title={t("databases.backups.now")}
              description={t("databases.mysql.backup.where")}
            >
              <Button variant="accent" disabled={!running} onClick={() => setBackup(true)}>
                {t("databases.backups.menu")}
              </Button>
            </SettingsCard>
            {m.backups.map((b) => (
              <SettingsCard
                key={b.dir}
                icon={<FluentIcon glyph={G.file} size={20} />}
                title={b.name}
                description={t("databases.backups.files", { count: b.files, size: formatSize(b.bytes) })}
              >
                {b.hasInventory && (
                  <Button
                    disabled={!running}
                    onClick={() => setCompare(b)}
                    title={t("databases.mysql.compare.buttonTitle")}
                  >
                    {t("databases.backups.compare")}
                  </Button>
                )}
              </SettingsCard>
            ))}
          </SettingsGroup>
        )}

        <ToolVersions tool="mysql" title={versionsTitle("mysql")} snap={s.mysql} catalog={catalog.catalog.data} />

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="mysql"
            catalog={catalog.catalog.data}
            loading={catalog.catalog.isPending}
            refreshing={catalog.refresh.isPending}
            onRefresh={() => catalog.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((i) => /mysql/i.test(i.name))}
          ok={t("databases.mysql.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
      {m && (
        <>
          <MigrateDialog open={migrate} onClose={() => setMigrate(false)} />
          <BackupDialog open={backup} onClose={() => setBackup(false)} info={m} />
          <CompareDialog before={compare} onClose={() => setCompare(null)} info={m} />
          <RootPasswordDialog mode={pwMode} onClose={() => setPwMode(null)} info={m} />
        </>
      )}
    </>
  );
}
