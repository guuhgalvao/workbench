// PostgreSQL screen (phase 12): the service, the cluster (data\postgresql\<major>),
// PostGIS, the port, the password of postgres (asked, or remembered with the
// DPAPI of Windows), the migration of the PostgreSQL 17 of Windows (run in the
// console, shown here with its comparison), backups and the versions.
import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { getState } from "../../lib/api";
import {
  applyPostgresInit,
  getPostgresInfo,
  installPostgis,
  type MigrationView,
  openPostgresBackups,
  openPostgresTerminal,
  postgresBackup,
  postgresForgetPassword,
  type PostgresInfo,
  postgresRememberPassword,
  setPostgresPassword,
  setPostgresPort,
} from "./api";
import { formatNumber, formatSize } from "../../lib/format";
import { getT, useT } from "../../lib/i18n";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Expander, ExpanderRow, InfoBar, PageHeader, SettingsCard, SettingsGroup } from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { scrollToSection } from "../../lib/navigation";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { PasswordAsk, PasswordField, SUPER } from "./MysqlPage";
import {
  AvailableTool,
  ToolIntegration,
  ToolPending,
  ToolVersions,
  useCatalog,
  versionsTitle,
} from "../../components/ToolParts";
import { Confirm, List } from "../../components/VersionDialogs";
import { ServiceCard, useServices } from "../../components/ServiceCard";
import { AdminButton } from "../doctor/AdminDialog";

const ASCII = /^[\x21-\x7e]{8,128}$/;

/** The rules of the password of postgres (it reaches the server only as a
 * SCRAM verifier). */
function passwordProblem(p: string): string | null {
  if (!p) return null;
  return ASCII.test(p) ? null : getT()("databases.postgres.password.rules");
}

// ------------------------------------------------------------- init

function InitDialog({ open, onClose, info }: { open: boolean; onClose: () => void; info: PostgresInfo }) {
  const t = useT();
  const qc = useQueryClient();
  const [pw, setPw] = useState("");
  const [again, setAgain] = useState("");
  const [remember, setRemember] = useState(true);
  const [locale, setLocale] = useState(info.defaultLocale);
  const run = useMutation({
    mutationFn: () => applyPostgresInit(pw, remember, locale || null),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["postgres-info"] });
      qc.invalidateQueries({ queryKey: ["services"] });
    },
  });
  const close = () => {
    setPw("");
    setAgain("");
    run.reset();
    onClose();
  };
  const problem = passwordProblem(pw);
  return (
    <Confirm
      open={open}
      onClose={close}
      title={t("databases.postgres.init.title")}
      description={t("databases.postgres.init.description", { dir: info.cluster ?? "data\\postgresql" })}
      confirm={t("databases.postgres.init.confirm")}
      onConfirm={() => run.mutate()}
      canConfirm={!!pw && !problem && pw === again}
      busy={run.isPending}
      done={run.isSuccess}
    >
      {!run.isSuccess && (
        <div className="flex flex-col gap-3">
          <PasswordField label={t("databases.password.of", { user: SUPER.postgresql })} value={pw} onChange={setPw} autoFocus />
          <PasswordField label={t("databases.password.sameAgain")} value={again} onChange={setAgain} />
          {problem && <p className="text-caption text-caution">{problem}</p>}
          {again && pw !== again && <p className="text-caption text-caution">{t("databases.password.differ")}</p>}
          <label className="flex flex-col gap-1 text-body">
            {t("databases.postgres.init.locale")}
            <input className="textbox w-72" value={locale} onChange={(e) => setLocale(e.target.value)} />
            <span className="text-caption text-fg-2">
              {t("databases.postgres.init.localeHelp")}
            </span>
          </label>
          <label className="flex items-center gap-2 text-body text-fg-2">
            <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
            {t("databases.password.remember")}
          </label>
        </div>
      )}
      {run.isError && (
        <InfoBar status="error" title={t("databases.postgres.init.failed")} detail={String(run.error)} />
      )}
      {run.isSuccess && (
        <InfoBar status="ok" title={t("databases.postgres.init.done", { dir: run.data })}>
          {t("databases.postgres.init.next")}
        </InfoBar>
      )}
    </Confirm>
  );
}

// ------------------------------------------------------------- password

function PasswordDialog({
  mode,
  onClose,
  info,
}: {
  mode: "remember" | "change" | null;
  onClose: () => void;
  info: PostgresInfo;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [current, setCurrent] = useState<string | null>(null);
  const [next, setNext] = useState("");
  const [again, setAgain] = useState("");
  const [remember, setRemember] = useState(true);
  const run = useMutation({
    mutationFn: () => (mode === "remember" ? postgresRememberPassword(next) : setPostgresPassword(current, next, remember)),
    onSettled: () => qc.invalidateQueries({ queryKey: ["postgres-info"] }),
  });
  const close = () => {
    setCurrent(null);
    setNext("");
    setAgain("");
    run.reset();
    onClose();
  };
  const problem = mode === "change" ? passwordProblem(next) : null;
  const ok = mode === "remember" ? next.length > 0 : next.length > 0 && !problem && next === again;
  return (
    <Confirm
      open={mode !== null}
      onClose={close}
      title={
        mode === "remember" ? t("databases.postgres.password.rememberTitle") : t("databases.postgres.password.changeTitle")
      }
      description={
        mode === "remember"
          ? t("databases.postgres.password.rememberDescription")
          : t("databases.postgres.password.changeDescription")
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
              engine="postgresql"
              label={t("databases.password.current", { user: SUPER.postgresql })}
            />
          )}
          <PasswordField
            label={mode === "remember" ? t("databases.password.of", { user: SUPER.postgresql }) : t("databases.password.new")}
            value={next}
            onChange={setNext}
            autoFocus={mode === "remember"}
          />
          {mode === "change" && (
            <>
              <PasswordField label={t("databases.password.newAgain")} value={again} onChange={setAgain} />
              {problem && <p className="text-caption text-caution">{problem}</p>}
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

function BackupDialog({ open, onClose, info }: { open: boolean; onClose: () => void; info: PostgresInfo }) {
  const t = useT();
  const qc = useQueryClient();
  const [pw, setPw] = useState<string | null>(null);
  const [remember, setRemember] = useState(false);
  const run = useMutation({
    mutationFn: () => postgresBackup(pw, remember),
    onSettled: () => qc.invalidateQueries({ queryKey: ["postgres-info"] }),
  });
  return (
    <Confirm
      open={open}
      onClose={() => {
        setPw(null);
        run.reset();
        onClose();
      }}
      title={t("databases.postgres.backup.title")}
      description={t("databases.postgres.backup.description")}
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
          engine="postgresql"
          label={t("databases.password.of", { user: SUPER.postgresql })}
        />
      )}
      {run.isError && <InfoBar status="error" title={t("databases.backup.failed")} detail={String(run.error)} />}
      {run.isSuccess && <InfoBar status="ok" title={t("databases.postgres.backup.done", { dir: run.data })} />}
    </Confirm>
  );
}

// ------------------------------------------------------------- migration

function MigrationRow({ m }: { m: MigrationView }) {
  const t = useT();
  const status = !m.restored ? "info" : m.differences && m.differences.length === 0 ? "ok" : "warning";
  return (
    <ExpanderRow
      title={
        <span className="flex items-center gap-2">
          <StatusIcon status={status} size={12} />
          {m.name}
        </span>
      }
      description={
        <>
          {m.source && `${t("databases.postgres.migration.from", { source: m.source })} `}
          {m.databases.length > 0 && `${t("databases.postgres.migration.databases", { list: m.databases.join(", ") })} `}
          {!m.restored && t("databases.postgres.migration.readOnly")}
          {m.restored &&
            (m.differences && m.differences.length === 0
              ? t("databases.postgres.migration.same", { tables: m.tables, rows: formatNumber(m.rows) })
              : t("databases.postgres.migration.withDifferences", { count: m.differences?.length ?? 0 }))}
          {m.differences && m.differences.length > 0 && (
            <List title={t("databases.postgres.migration.differences")} items={m.differences} tone="warning" />
          )}
          {m.notes.length > 0 && <List title={t("databases.postgres.migration.notes")} items={m.notes} />}
        </>
      }
    >
      <Button onClick={() => openPostgresBackups(m.dir)}>
        <FluentIcon glyph={G.folder} />
        {t("versions.tool.openFolder")}
      </Button>
    </ExpanderRow>
  );
}

// ------------------------------------------------------------- page

export function PostgresPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const info = useQuery({ queryKey: ["postgres-info"], queryFn: getPostgresInfo, refetchInterval: 10_000 });
  const svc = useServices();
  const catalog = useCatalog("postgresql");
  const jobs = useJobs().filter((j) => j.tool === "postgresql" && (j.kind === "install" || j.kind === "update"));
  const [init, setInit] = useState(false);
  const [backup, setBackup] = useState(false);
  const [pwMode, setPwMode] = useState<"remember" | "change" | null>(null);
  const [port, setPort] = useState<string | null>(null);
  const act = useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["postgres-info"] });
      qc.invalidateQueries({ queryKey: ["services"] });
    },
  });

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;
  const s = state.data;
  const p = info.data;
  const service = svc.data?.services.find((x) => x.key === "postgresql");
  const running = service?.state === "running";
  const installed = s.postgresql.versions.length > 0;
  const win = p?.windows.find((w) => w.running || w.automatic);
  const portNum = port === null ? null : Number(port);
  return (
    <>
      <PageHeader
        subtitle={
          s.postgresql.active ? (
            <>
              PostgreSQL {s.postgresql.active}
              {p?.postgis && ` ${t("databases.postgres.withPostgis", { version: p.postgis })}`}
              {p && (
                <span className="text-fg-3">
                  {" "}
                  · {t("databases.mysql.listen", { port: p.port })}
                </span>
              )}
            </>
          ) : (
            (s.postgresql.activeProblem ?? t("databases.postgres.none"))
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
                  title: t("databases.postgres.terminalTitle"),
                  onClick: () => act.mutate(() => openPostgresTerminal(false)),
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
        {p && win && (
          <InfoBar
            status={p.port === 5432 && win.running ? "warning" : "info"}
            title={t(
              win.running
                ? win.automatic
                  ? "databases.postgres.windows.runningAuto"
                  : "databases.postgres.windows.runningManual"
                : win.automatic
                  ? "databases.postgres.windows.stoppedAuto"
                  : "databases.postgres.windows.stoppedManual",
              { name: win.name },
            )}
          >
            {p.port === 5432 && win.running ? `${t("databases.postgres.windows.port")} ` : ""}
            {t("databases.postgres.windows.script")}
            {(win.running || win.automatic) && (
              <div className="mt-2">
                <AdminButton request={{ action: "pg-service", options: { service: win.name } }} />
              </div>
            )}
          </InfoBar>
        )}
        {installed && service && (
          <SettingsGroup>
            <ServiceCard s={service} autostart={!!svc.data?.autostart.postgresql} />
          </SettingsGroup>
        )}

        {p && installed && (
          <SettingsGroup title={t("databases.postgres.cluster.title")}>
            {!p.clusterExists && (
              <InfoBar status="info" title={t("databases.postgres.cluster.emptyTitle", { dir: p.cluster ?? "data\\postgresql" })}>
                {t("databases.postgres.cluster.empty")}
              </InfoBar>
            )}
            <SettingsCard
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={t("databases.mysql.data.folder")}
              description={<span className="selectable text-mono break-all">{p.cluster}</span>}
            >
              {!p.clusterExists && (
                <Button variant="accent" disabled={running} onClick={() => setInit(true)}>
                  {t("databases.postgres.cluster.create")}
                </Button>
              )}
            </SettingsCard>
            <SettingsCard
              icon={<FluentIcon glyph={G.globe} size={20} />}
              title={p.postgis ? `PostGIS ${p.postgis}` : t("databases.postgres.postgis.missing")}
              description={p.postgis ? t("databases.postgres.postgis.inside") : t("databases.postgres.postgis.about")}
            >
              {!p.postgis && (
                <Button
                  disabled={running || act.isPending}
                  title={running ? t("databases.postgres.postgis.stopFirst") : undefined}
                  onClick={() => act.mutate(installPostgis)}
                >
                  <FluentIcon glyph={G.download} />
                  {act.isPending ? t("databases.postgres.postgis.installing") : t("databases.postgres.postgis.install")}
                </Button>
              )}
            </SettingsCard>
            <SettingsCard
              icon={<FluentIcon glyph={G.plug} size={20} />}
              title={t("databases.postgres.port.title")}
              description={t("databases.postgres.port.description")}
            >
              <input
                className="textbox w-24"
                inputMode="numeric"
                value={port ?? String(p.port)}
                onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))}
              />
              <Button
                disabled={portNum === null || !portNum || portNum > 65535 || portNum === p.port}
                onClick={() =>
                  act.mutate(async () => {
                    await setPostgresPort(portNum!);
                    setPort(null);
                  })
                }
              >
                {t("databases.postgres.port.save")}
              </Button>
            </SettingsCard>
          </SettingsGroup>
        )}

        {p && installed && p.clusterExists && (
          <SettingsGroup title={t("databases.postgres.password.title")}>
            <SettingsCard
              icon={<FluentIcon glyph={G.lock} size={20} />}
              title={p.passwordRemembered ? t("databases.password.isKept") : t("databases.password.isAsked")}
              description={t("databases.postgres.password.why")}
            >
              {p.passwordRemembered ? (
                <Button onClick={() => act.mutate(postgresForgetPassword)}>{t("databases.password.forget")}</Button>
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

        {p && installed && p.clusterExists && (
          <SettingsGroup title={t("databases.postgres.migration.title")}>
            <Expander
              icon={<FluentIcon glyph={G.sync} size={20} />}
              title={
                p.migrations.some((m) => m.restored && m.differences?.length === 0)
                  ? t("databases.postgres.migration.checked")
                  : t("databases.postgres.migration.bring")
              }
              description={t("databases.postgres.migration.description")}
              actions={
                <Button onClick={() => act.mutate(() => openPostgresTerminal(true))}>
                  <FluentIcon glyph={G.terminal} />
                  {t("versions.tool.openTerminal")}
                </Button>
              }
            >
              <ExpanderRow
                title="1. wb postgres migrate dump --from-port 5432 --apply"
                description={t("databases.postgres.migration.dump")}
              />
              <ExpanderRow
                title={`2. wb postgres migrate restore ${t("databases.postgres.migration.folder")} --apply`}
                description={t("databases.postgres.migration.restore")}
              />
              {p.migrations.map((m) => (
                <MigrationRow key={m.dir} m={m} />
              ))}
            </Expander>
          </SettingsGroup>
        )}

        {p && installed && p.clusterExists && (
          <SettingsGroup title={t("databases.backups.title")}>
            <SettingsCard
              icon={<FluentIcon glyph={G.download} size={20} />}
              title={t("databases.backups.now")}
              description={t("databases.postgres.backup.where")}
            >
              <Button onClick={() => act.mutate(() => openPostgresBackups(null))}>
                <FluentIcon glyph={G.folder} />
                {t("versions.tool.openFolder")}
              </Button>
              <Button variant="accent" disabled={!running} onClick={() => setBackup(true)}>
                {t("databases.backups.menu")}
              </Button>
            </SettingsCard>
            {p.backups.slice(0, 5).map((b) => (
              <SettingsCard
                key={b.dir}
                icon={<FluentIcon glyph={G.file} size={20} />}
                title={b.name}
                description={t("databases.backups.files", { count: b.files, size: formatSize(b.bytes) })}
              />
            ))}
          </SettingsGroup>
        )}

        <ToolVersions tool="postgresql" title={versionsTitle("postgresql")} snap={s.postgresql} catalog={catalog.catalog.data} />

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="postgresql"
            catalog={catalog.catalog.data}
            loading={catalog.catalog.isPending}
            refreshing={catalog.refresh.isPending}
            onRefresh={() => catalog.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        <ToolIntegration
          items={s.integration.items.filter((i) => /postgres/i.test(i.name))}
          ok={t("databases.postgres.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
      {p && (
        <>
          <InitDialog open={init} onClose={() => setInit(false)} info={p} />
          <BackupDialog open={backup} onClose={() => setBackup(false)} info={p} />
          <PasswordDialog mode={pwMode} onClose={() => setPwMode(null)} info={p} />
        </>
      )}
    </>
  );
}
