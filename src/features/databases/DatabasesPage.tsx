// Bancos (phase 12): what only Workbench does with the databases of its MySQL
// and its PostgreSQL. The databases with their size and tables (import, export,
// empty and drop, in the queue), a new database (for a project or alone, for
// the user of Workbench or a user of its own; the .env keys shown, or written
// after a masked diff), the user of Workbench of each server, the check of the
// .env of the sites and the backups. Each part in an expander, closed by default.
import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  applyCreateDb,
  checkProjectConnections,
  type CreateOutcome,
  type DatabasesView,
  type DbPasswords,
  dropDbUser,
  type Engine,
  type EngineView,
  getDatabases,
  getDbUserPassword,
  grantDbUserAll,
  openDbBackups,
  openFileFolder,
  type OtherUser,
  pickExportFile,
  pickSqlFile,
  planCreateDb,
  type ProjectCheck,
  resetDbUserPassword,
  setDbUserPerDatabase,
  startDbBackup,
  startDbExport,
  startDbImport,
  startDbWipe,
  unlockDatabases,
} from "./api";
import { formatSize } from "../../lib/format";
import { getT, type TextKey, useT } from "../../lib/i18n";
import type { Page } from "../../components/NavPane";
import { FluentIcon, G } from "../../components/FluentIcon";
import {
  Expander,
  ExpanderRow,
  InfoBar,
  LoadingState,
  PageHeader,
  Segmented,
  SettingsCard,
  SettingsGroup,
} from "../../components/Settings";
import { StatusIcon, type Status } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { MoreMenu } from "../../components/settings/MoreMenu";
import { scrollToSection } from "../../lib/navigation";
import { Switch } from "../../components/ui/switch";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { SqliteGroup } from "./SqliteParts";
import { PasswordAsk, SERVER as LABEL, SUPER } from "./MysqlPage";
import { Confirm, DiffView, List } from "../../components/VersionDialogs";

const ENGINES: Engine[] = ["mysql", "postgresql"];

// ------------------------------------------------------------- password

function UnlockDialog({
  engine,
  onClose,
  onDone,
}: {
  engine: Engine | null;
  onClose: () => void;
  onDone: (engine: Engine, password: string, remembered: boolean) => void;
}) {
  const t = useT();
  const [pw, setPw] = useState<string | null>("");
  const [remember, setRemember] = useState(true);
  const run = useMutation({
    mutationFn: () => unlockDatabases(engine!, pw ?? "", remember),
    onSuccess: () => {
      onDone(engine!, pw ?? "", remember);
      setPw("");
      onClose();
    },
  });
  return (
    <Confirm
      open={engine !== null}
      onClose={() => {
        setPw("");
        run.reset();
        onClose();
      }}
      title={engine ? t("databases.password.label", { user: SUPER[engine], server: LABEL[engine] }) : ""}
      description={t("databases.unlock.description")}
      confirm={t("databases.unlock.confirm")}
      onConfirm={() => run.mutate()}
      canConfirm={!!pw}
      busy={run.isPending}
      done={false}
    >
      {engine && (
        <PasswordAsk
          remembered={false}
          value={pw}
          onChange={setPw}
          remember={remember}
          onRemember={setRemember}
          engine={engine}
        />
      )}
      {run.isError && <InfoBar status="error" title={t("databases.unlock.refused")} detail={String(run.error)} />}
    </Confirm>
  );
}

// ------------------------------------------------------------- engine list

/** The databases of the server itself: never emptied or dropped here. */
const isSystem = (engine: Engine, db: string) =>
  engine === "postgresql" ? ["postgres", "template0", "template1"].includes(db) : false;

function EngineExpander({
  v,
  onUnlock,
  onImport,
  onExport,
  onWipe,
  onOpen,
}: {
  v: EngineView;
  onUnlock: () => void;
  onImport: (db: string) => void;
  onExport: (db: string) => void;
  onWipe: (db: string, drop: boolean) => void;
  onOpen: () => void;
}) {
  const t = useT();
  const total = v.databases.reduce((s, d) => s + d.bytes, 0);
  const label = LABEL[v.engine];
  let description: string;
  if (!v.installed) description = t("databases.engine.notInstalled");
  else if (!v.running) description = t("databases.engine.stopped");
  else if (v.needsPassword) description = t("databases.engine.needsPassword", { user: SUPER[v.engine] });
  else if (v.error) description = v.error;
  else
    description = t("databases.engine.summary", { count: v.databases.length, size: formatSize(total), port: v.port });
  return (
    <Expander
      icon={<FluentIcon glyph={G.server} size={20} />}
      title={label}
      description={description}
      actions={
        !v.installed || !v.running ? (
          <Button onClick={onOpen}>{t("databases.engine.open", { server: label })}</Button>
        ) : v.needsPassword ? (
          <Button variant="accent" onClick={onUnlock}>
            {t("databases.engine.givePassword")}
          </Button>
        ) : undefined
      }
    >
      {v.databases.length === 0 && (
        <ExpanderRow description={v.running && !v.needsPassword ? t("databases.engine.noDatabases") : description} />
      )}
      {v.databases.map((d) => (
        <ExpanderRow
          key={d.name}
          title={<span className="selectable">{d.name}</span>}
          description={[
            t("databases.engine.tables", { count: d.tables }),
            formatSize(d.bytes),
            d.owner ? t("databases.engine.owner", { owner: d.owner }) : null,
          ]
            .filter(Boolean)
            .join(" · ")}
        >
          <Button onClick={() => onExport(d.name)} title={t("databases.engine.exportTitle")}>
            <FluentIcon glyph={G.download} />
            {t("databases.engine.export")}
          </Button>
          <MoreMenu
            items={[
              { label: t("databases.engine.import"), glyph: G.upload, onSelect: () => onImport(d.name) },
              ...(isSystem(v.engine, d.name)
                ? []
                : [
                    { label: t("databases.engine.empty"), glyph: G.broom, onSelect: () => onWipe(d.name, false) },
                    { label: t("databases.engine.drop"), glyph: G.delete, danger: true, onSelect: () => onWipe(d.name, true) },
                  ]),
            ]}
          />
        </ExpanderRow>
      ))}
    </Expander>
  );
}

// ------------------------------------------------------------- empty, drop

function WipeDialog({
  target,
  onClose,
  onConfirm,
}: {
  target: { engine: Engine; db: string; drop: boolean } | null;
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
  const { engine, db, drop } = target;
  const pg = engine === "postgresql";
  const values = { db, server: LABEL[engine] };
  return (
    <Confirm
      open
      onClose={close}
      title={drop ? t("databases.wipe.dropTitle", { db }) : t("databases.wipe.emptyTitle", { db })}
      description={
        drop
          ? t(pg ? "databases.wipe.dropPg" : "databases.wipe.dropMysql", values)
          : t(pg ? "databases.wipe.emptyPg" : "databases.wipe.emptyMysql", values)
      }
      confirm={drop ? t("databases.wipe.drop") : t("databases.wipe.empty")}
      onConfirm={() => {
        onConfirm(backup);
        close();
      }}
      canConfirm={typed === db}
      busy={false}
      done={false}
    >
      <label className="flex items-center gap-2 text-body">
        <input type="checkbox" checked={backup} onChange={(e) => setBackup(e.target.checked)} />
        {t("databases.wipe.backup", { engine })}
      </label>
      {!backup && (
        <InfoBar status="warning" title={t("databases.wipe.noBackupTitle")}>
          {t("databases.wipe.noBackup")}
        </InfoBar>
      )}
      <label className="flex flex-col gap-1 text-body">
        {t("databases.wipe.type")}
        <input className="textbox w-80" value={typed} placeholder={db} onChange={(e) => setTyped(e.target.value)} />
      </label>
      <p className="text-caption text-fg-2">{t("databases.queued")}</p>
    </Confirm>
  );
}

// ------------------------------------------------------------- user of Workbench

function UserRow({ v, password }: { v: EngineView; password: string | null }) {
  const t = useT();
  const qc = useQueryClient();
  const [shown, setShown] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const reveal = useMutation({
    mutationFn: () => getDbUserPassword(v.engine),
    onSuccess: (p) => setShown(p ?? ""),
  });
  const copy = useMutation({
    mutationFn: async () => {
      const p = await getDbUserPassword(v.engine);
      if (p) await navigator.clipboard.writeText(p);
    },
  });
  const reset = useMutation({
    mutationFn: () => resetDbUserPassword(v.engine, password),
    onSuccess: () => {
      setShown(null);
      qc.invalidateQueries({ queryKey: ["databases"] });
    },
  });
  const grant = useMutation({
    mutationFn: () => grantDbUserAll(v.engine, password),
    onSettled: () => qc.invalidateQueries({ queryKey: ["databases"] }),
  });
  const u = v.sharedUser;
  const ready = v.running && !v.needsPassword && u !== null;
  let description: string;
  if (!u) description = v.running ? t("databases.user.needsPassword", { user: SUPER[v.engine] }) : t("databases.user.startToSee");
  else if (!u.exists) description = `${u.name} · ${t("databases.user.notYet")}`;
  else
    description = [
      u.name,
      u.allDatabases ? t("databases.user.allDatabases") : t("databases.user.ownDatabases"),
      u.remembered ? t("databases.user.remembered") : t("databases.user.notRemembered"),
    ].join(" · ");
  return (
    <ExpanderRow
      title={LABEL[v.engine]}
      description={
        <>
          {description}
          {shown !== null && (
            <span className="selectable ms-2 text-mono text-fg-1">{shown || t("databases.user.noneRemembered")}</span>
          )}
        </>
      }
    >
      {u?.remembered && (
        <>
          <Button
            onClick={() => (shown !== null ? setShown(null) : reveal.mutate())}
            title={shown !== null ? t("databases.user.hidePassword") : t("databases.user.showPassword")}
          >
            {shown !== null ? t("databases.user.hide") : t("databases.user.show")}
          </Button>
          <Button onClick={() => copy.mutate()} title={t("databases.user.copyTitle")}>
            <FluentIcon glyph={G.copy} />
            {copy.isSuccess ? t("databases.user.copied") : t("common.actions.copy")}
          </Button>
        </>
      )}
      {u?.exists && !u.allDatabases && (
        <Button
          disabled={!ready || grant.isPending}
          onClick={() => grant.mutate()}
          title={v.engine === "mysql" ? t("databases.user.grantMysql") : t("databases.user.grantPg")}
        >
          {t("databases.user.grant")}
        </Button>
      )}
      {u && (u.exists || u.remembered) && (
        <Button disabled={!ready} onClick={() => setConfirming(true)} title={t("databases.user.newPasswordTitle")}>
          {t("databases.user.newPassword")}
        </Button>
      )}
      {grant.isError && <span className="text-caption text-critical">{String(grant.error)}</span>}
      <Confirm
        open={confirming}
        onClose={() => {
          setConfirming(false);
          reset.reset();
        }}
        title={t("databases.user.resetTitle", { user: u?.name ?? "workbench", server: LABEL[v.engine] })}
        description={t("databases.user.resetDescription")}
        confirm={t("databases.user.resetConfirm")}
        onConfirm={() => reset.mutate()}
        canConfirm
        busy={reset.isPending}
        done={reset.isSuccess}
      >
        {reset.isError && (
          <InfoBar status="error" title={t("databases.user.resetFailed")} detail={String(reset.error)} />
        )}
        {reset.isSuccess && <InfoBar status="ok" title={t("databases.user.resetDone")} />}
      </Confirm>
    </ExpanderRow>
  );
}

function otherText(o: OtherUser) {
  const t = getT();
  const parts: string[] = [t("databases.user.other")];
  if (o.hosts.length > 0) parts.push(t("databases.user.hosts", { list: o.hosts.join(", ") }));
  if (o.superuser) parts.push(t("databases.user.superuser"));
  if (o.owns.length > 0) parts.push(t("databases.user.owns", { list: o.owns.join(", ") }));
  return parts.join(" · ");
}

function dropUserText(engine: Engine, o: OtherUser) {
  const t = getT();
  if (engine === "mysql")
    return o.hosts.length > 1
      ? t("databases.user.dropMysqlHosts", { hosts: o.hosts.join(", ") })
      : t("databases.user.dropMysql");
  return o.owns.length > 0 ? t("databases.user.dropPgOwns", { list: o.owns.join(", ") }) : t("databases.user.dropPg");
}

function UsersExpander({ data, passwords }: { data: DatabasesView; passwords: DbPasswords }) {
  const t = useT();
  const qc = useQueryClient();
  const [dropping, setDropping] = useState<{ engine: Engine; user: OtherUser } | null>(null);
  const mode = useMutation({
    mutationFn: (on: boolean) => setDbUserPerDatabase(on),
    onSettled: () => qc.invalidateQueries({ queryKey: ["databases"] }),
  });
  const drop = useMutation({
    mutationFn: (x: { engine: Engine; user: OtherUser }) => dropDbUser(x.engine, x.user.name, passwords[x.engine]),
    onSettled: () => qc.invalidateQueries({ queryKey: ["databases"] }),
  });
  const dropDialog = dropping && (
    <Confirm
      open
      onClose={() => {
        setDropping(null);
        drop.reset();
      }}
      title={t("databases.user.dropTitle", { user: dropping.user.name, server: LABEL[dropping.engine] })}
      description={dropUserText(dropping.engine, dropping.user)}
      confirm={t("databases.wipe.drop")}
      onConfirm={() => drop.mutate(dropping)}
      canConfirm={!drop.isSuccess}
      busy={drop.isPending}
      done={drop.isSuccess}
    >
      {drop.isError && <InfoBar status="error" title={t("databases.user.dropFailed")} detail={String(drop.error)} />}
      {drop.isSuccess && <InfoBar status="ok" title={t("databases.user.dropped")} />}
    </Confirm>
  );
  return (
    <Expander
      icon={<FluentIcon glyph={G.person} size={20} />}
      title={t("databases.user.title")}
      description={data.userPerDatabase ? t("databases.user.perDatabase") : t("databases.user.shared")}
    >
      {ENGINES.map((e) => (
        <UserRow key={e} v={data[e]} password={passwords[e]} />
      ))}
      {ENGINES.flatMap((e) =>
        data[e].otherUsers.map((o) => (
          <ExpanderRow
            key={`${e}-${o.name}`}
            title={
              <span>
                <span className="selectable">{o.name}</span>{" "}
                <span className="text-caption text-fg-3">{LABEL[e]}</span>
              </span>
            }
            description={otherText(o)}
          >
            <Button onClick={() => setDropping({ engine: e, user: o })}>
              <FluentIcon glyph={G.delete} />
              {t("databases.engine.drop")}
            </Button>
          </ExpanderRow>
        )),
      )}
      <ExpanderRow title={t("databases.user.oneEach")} description={t("databases.user.oneEachDescription")}>
        <Switch
          checked={data.userPerDatabase}
          disabled={mode.isPending}
          aria-label={t("databases.user.oneEach")}
          onCheckedChange={(v) => mode.mutate(v)}
        />
      </ExpanderRow>
      {dropDialog}
    </Expander>
  );
}

// ------------------------------------------------------------- create

/** A database name from a folder, as the core does (`dbtools::name_for`). */
const nameFor = (folder: string) => {
  let s = (folder.split("\\").pop() ?? "").toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");
  if (s && !/^[a-z]/.test(s)) s = `db_${s}`;
  return s;
};

function planText(p: { database: string; user: string; shared: boolean; newUser: boolean; port: number }) {
  const key: TextKey = p.shared
    ? p.newUser
      ? "databases.create.planSharedNew"
      : "databases.create.planShared"
    : "databases.create.planOwn";
  return getT()(key, { db: p.database, user: p.user, port: p.port });
}

function CreateExpander({
  data,
  passwords,
  onCreated,
}: {
  data: DatabasesView;
  passwords: DbPasswords;
  onCreated: () => void;
}) {
  const t = useT();
  const [engine, setEngine] = useState<Engine>("postgresql");
  const [project, setProject] = useState("");
  const [name, setName] = useState("");
  const [user, setUser] = useState("");
  const [writeEnv, setWriteEnv] = useState(true);
  const [confirming, setConfirming] = useState(false);
  const ready = data[engine].running && !data[engine].needsPassword;
  const perDb = data.userPerDatabase;
  const proj = project || null;
  const withEnv = !!proj && writeEnv;
  const plan = useQuery({
    queryKey: ["db-create-plan", engine, project, name, user, perDb],
    queryFn: () => planCreateDb(engine, proj, name || null, perDb ? user || null : null, passwords[engine]),
    enabled: confirming,
    gcTime: 0,
  });
  const run = useMutation({
    mutationFn: () => applyCreateDb(engine, proj, name || null, perDb ? user || null : null, withEnv, passwords[engine]),
    onSuccess: onCreated,
  });
  const p = plan.data;
  return (
    <Expander
      icon={<FluentIcon glyph={G.add} size={20} />}
      title={t("databases.create.title")}
      description={perDb ? t("databases.create.perDatabase") : t("databases.create.shared")}
    >
      <div className="flex flex-col gap-3 py-3 pe-4 ps-[52px]">
        <Segmented
          label={t("databases.create.server")}
          options={(["postgresql", "mysql"] as Engine[]).map((e) => ({ value: e, label: LABEL[e] }))}
          value={engine}
          onChange={setEngine}
        />
        <div className="flex flex-wrap gap-3">
          <label className="flex flex-col gap-1 text-body">
            {t("databases.create.database")}
            <input
              className="textbox w-60"
              placeholder={proj ? nameFor(proj) : t("databases.create.databasePlaceholder")}
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </label>
          <label className="flex flex-col gap-1 text-body">
            {t("databases.create.project")}
            <select className="textbox w-80" value={project} onChange={(e) => setProject(e.target.value)}>
              <option value="">{t("databases.create.noProject")}</option>
              {data.projects.map((x) => (
                <option key={x.folder} value={x.folder}>
                  {x.hasEnv ? x.name : t("databases.create.noEnv", { name: x.name })}
                </option>
              ))}
            </select>
          </label>
          {perDb && (
            <label className="flex flex-col gap-1 text-body">
              {t("databases.create.user")}
              <input
                className="textbox w-60"
                placeholder={name || (proj ? nameFor(proj) : t("databases.create.userPlaceholder"))}
                value={user}
                onChange={(e) => setUser(e.target.value)}
              />
            </label>
          )}
        </div>
        <p className="text-caption text-fg-2">
          {t("databases.create.rules")}{" "}
          {perDb
            ? t("databases.create.userCreated")
            : t("databases.create.sharedUser", { user: data[engine].sharedUser?.name ?? "workbench" })}
        </p>
        {proj && (
          <label className="flex items-center gap-2 text-body text-fg-2">
            <input type="checkbox" checked={writeEnv} onChange={(e) => setWriteEnv(e.target.checked)} />
            {t("databases.create.writeEnv")}
          </label>
        )}
        {!ready && (
          <p className="text-caption text-caution">
            {t("databases.create.notReady", { server: LABEL[engine], user: SUPER[engine] })}
          </p>
        )}
        <div>
          <Button variant="accent" disabled={(!proj && !name) || !ready} onClick={() => setConfirming(true)}>
            {t("databases.create.preview")}
          </Button>
        </div>
      </div>
      <Confirm
        open={confirming}
        onClose={() => {
          setConfirming(false);
          run.reset();
        }}
        title={t("databases.create.dialogTitle", { server: LABEL[engine] })}
        description={p ? planText(p.plan) : t("databases.create.planning")}
        confirm={t("databases.create.confirm")}
        onConfirm={() => run.mutate()}
        canConfirm={!!p && p.plan.problems.length === 0}
        busy={run.isPending}
        done={run.isSuccess}
      >
        {plan.isError && (
          <InfoBar status="error" title={t("databases.create.planFailed")} detail={String(plan.error)} />
        )}
        {p && p.plan.problems.length > 0 && (
          <List title={t("databases.create.problems")} items={p.plan.problems} tone="warning" />
        )}
        {p && withEnv && !run.isSuccess && (
          <>
            <p className="text-body text-fg-2">
              {p.envExists ? t("databases.create.envChanges") : t("databases.create.envNew")}
            </p>
            <DiffView hunks={p.envHunks} what={t("databases.create.theEnv")} />
          </>
        )}
        {run.isError && <InfoBar status="error" title={t("databases.create.failed")} detail={String(run.error)} />}
        {run.isSuccess && <CreatedKeys out={run.data} shared={!!p?.plan.shared} />}
      </Confirm>
    </Expander>
  );
}

function CreatedKeys({ out, shared }: { out: CreateOutcome; shared: boolean }) {
  const t = useT();
  const [show, setShow] = useState(false);
  const text = out.keys.map(([k, v]) => `${k}=${v}`).join("\n");
  return (
    <div className="flex flex-col gap-2">
      <InfoBar status="ok" title={t("databases.created.title")}>
        {out.envWritten
          ? out.envBackup
            ? t("databases.created.writtenBackup")
            : t("databases.created.written")
          : shared
            ? t("databases.created.shared")
            : t("databases.created.copyNow")}
      </InfoBar>
      <pre className="selectable rounded-control border border-card-stroke bg-card p-3 text-mono">
        {out.keys.map(([k, v]) => `${k}=${k === "DB_PASSWORD" && !show ? "••••••••" : v}`).join("\n")}
      </pre>
      <div className="flex gap-2">
        <Button onClick={() => setShow((s) => !s)}>
          {show ? t("databases.user.hidePassword") : t("databases.user.showPassword")}
        </Button>
        <Button onClick={() => navigator.clipboard.writeText(text)}>
          <FluentIcon glyph={G.copy} />
          {t("databases.created.copyKeys")}
        </Button>
      </div>
    </div>
  );
}

// ------------------------------------------------------------- check

const checkStatus: Record<ProjectCheck["result"], Status> = {
  ok: "ok",
  refused: "error",
  "no-database": "error",
  error: "error",
  remote: "info",
  "other-port": "warning",
  "no-env": "info",
  incomplete: "info",
};
const checkText: Record<ProjectCheck["result"], TextKey> = {
  ok: "databases.check.result.ok",
  refused: "databases.check.result.refused",
  "no-database": "databases.check.result.noDatabase",
  error: "databases.check.result.error",
  remote: "databases.check.result.remote",
  "other-port": "databases.check.result.otherPort",
  "no-env": "databases.check.result.noEnv",
  incomplete: "databases.check.result.incomplete",
};

function CheckExpander() {
  const t = useT();
  const run = useMutation({ mutationFn: checkProjectConnections });
  const list = run.data ?? [];
  const local = list.filter((c) => !["remote", "no-env", "incomplete"].includes(c.result));
  const bad = list.filter((c) => checkStatus[c.result] === "error").length;
  return (
    <Expander
      icon={<FluentIcon glyph={G.health} size={20} />}
      title={t("databases.check.title")}
      description={
        run.isSuccess
          ? bad === 0
            ? t("databases.check.allOk", { count: local.length })
            : t("databases.check.someBad", { count: local.length, bad })
          : t("databases.check.description")
      }
      actions={
        <Button disabled={run.isPending} onClick={() => run.mutate()}>
          <FluentIcon glyph={G.refresh} />
          {run.isPending ? t("databases.check.running") : t("databases.check.run")}
        </Button>
      }
    >
      {run.isError && (
        <ExpanderRow>
          <InfoBar status="error" title={t("databases.failed")} detail={String(run.error)} />
        </ExpanderRow>
      )}
      {!run.isSuccess && !run.isError && <ExpanderRow description={t("databases.check.hint")} />}
      {list.map((c) => (
        <ExpanderRow
          key={c.folder}
          title={
            <span className="flex items-center gap-2">
              <StatusIcon status={checkStatus[c.result]} size={12} />
              {c.project}
              {c.connection && <span className="text-caption text-fg-3">{c.connection}</span>}
            </span>
          }
          description={`${t(checkText[c.result])}${c.detail && c.result !== "ok" ? `: ${c.detail}` : ""}`}
        />
      ))}
    </Expander>
  );
}

// ------------------------------------------------------------- page

export function DatabasesPage({ onOpen }: { onOpen: (p: Page) => void }) {
  const t = useT();
  const qc = useQueryClient();
  const [passwords, setPasswords] = useState<DbPasswords>({ mysql: null, postgresql: null });
  const [unlock, setUnlock] = useState<Engine | null>(null);
  const [importTo, setImportTo] = useState<{ engine: Engine; db: string; file: string } | null>(null);
  const [wipe, setWipe] = useState<{ engine: Engine; db: string; drop: boolean } | null>(null);
  const q = useQuery({
    queryKey: ["databases", passwords],
    queryFn: () => getDatabases(passwords),
    refetchInterval: 30_000,
  });
  const jobs = useJobs().filter((j) => j.kind.startsWith("db-"));
  // A database imported, emptied or dropped: the list again.
  const finished = jobs
    .filter((j) => j.status === "done")
    .map((j) => j.id)
    .join(",");
  useEffect(() => {
    if (finished) qc.invalidateQueries({ queryKey: ["databases"] });
  }, [finished, qc]);
  const act = useMutation({
    mutationFn: (f: () => Promise<unknown>) => f(),
    onSettled: () => qc.invalidateQueries({ queryKey: ["jobs"] }),
  });
  const refresh = () => qc.invalidateQueries({ queryKey: ["databases"] });
  const exportDb = (engine: Engine, db: string) =>
    act.mutate(async () => {
      const file = await pickExportFile(db);
      if (file) await startDbExport(engine, db, file, passwords[engine]);
    });
  const importDb = (engine: Engine, db: string) =>
    act.mutate(async () => {
      const file = await pickSqlFile();
      if (file) setImportTo({ engine, db, file });
    });
  const d = q.data;
  const chips = useMemo(
    () =>
      d
        ? ENGINES.map((e) => {
            const v = d[e];
            const st: Status = !v.installed ? "info" : v.running ? "ok" : "warning";
            return (
              <span key={e} className="me-4 inline-flex items-center gap-1.5">
                <StatusIcon status={st} size={12} />
                {!v.installed
                  ? t("databases.page.notInstalled", { server: LABEL[e] })
                  : v.running
                    ? t("databases.page.onPort", { server: LABEL[e], port: v.port })
                    : t("databases.page.stopped", { server: LABEL[e] })}
              </span>
            );
          })
        : undefined,
    [d, t],
  );
  const lastExport = jobs.find((j) => j.kind === "db-export" && j.status === "done" && j.outcome?.db_file)?.outcome
    ?.db_file;
  return (
    <>
      <PageHeader
        subtitle={chips}
        commands={
          d && (
            <CommandBar
              primary={[
                {
                  label: t("databases.page.newDatabase"),
                  glyph: G.add,
                  accent: true,
                  onClick: () => scrollToSection(t("databases.page.databasesAndUsers")),
                },
                {
                  label: t("databases.page.checkConnections"),
                  glyph: G.check,
                  onClick: () => scrollToSection(t("databases.page.projects")),
                },
                {
                  label: t("databases.backups.title"),
                  glyph: G.download,
                  onClick: () => scrollToSection(t("databases.backups.title")),
                },
              ]}
            />
          )
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {q.isPending && <LoadingState />}
        {q.isError && <InfoBar status="error" title={t("databases.page.readFailed")} detail={String(q.error)} />}
        {act.isError && <InfoBar status="error" title={t("databases.failed")} detail={String(act.error)} />}
        {d && (
          <>
            <SettingsGroup title={t("databases.page.servers")}>
              {ENGINES.map((e) => (
                <EngineExpander
                  key={e}
                  v={d[e]}
                  onUnlock={() => setUnlock(e)}
                  onImport={(db) => importDb(e, db)}
                  onExport={(db) => exportDb(e, db)}
                  onWipe={(db, drop) => setWipe({ engine: e, db, drop })}
                  onOpen={() => onOpen(e)}
                />
              ))}
            </SettingsGroup>

            <SettingsGroup title={t("databases.page.databasesAndUsers")}>
              <CreateExpander data={d} passwords={passwords} onCreated={refresh} />
              <UsersExpander data={d} passwords={passwords} />
            </SettingsGroup>

            <SqliteGroup onOpen={() => onOpen("sqlite")} />

            <SettingsGroup title={t("databases.page.projects")}>
              <CheckExpander />
            </SettingsGroup>

            <SettingsGroup title={t("databases.backups.title")}>
              <Expander
                icon={<FluentIcon glyph={G.download} size={20} />}
                title={t("databases.page.backupsTitle")}
                description={t("databases.page.backupsDescription", { days: d.backupDays })}
              >
                {ENGINES.map((e) => {
                  const v = d[e];
                  return (
                    <div key={e}>
                      <ExpanderRow
                        title={
                          v.backups.length > 0
                            ? t("databases.page.lastBackup", { server: LABEL[e], name: v.backups[0].name })
                            : t("databases.page.noBackup", { server: LABEL[e] })
                        }
                        description={v.backups
                          .slice(0, 3)
                          .map((b) => `${b.name} (${formatSize(b.bytes)})`)
                          .join(" · ")}
                      >
                        <Button onClick={() => act.mutate(() => openDbBackups(e, null))}>
                          <FluentIcon glyph={G.folder} />
                          {t("versions.tool.openFolder")}
                        </Button>
                        <Button
                          disabled={!v.running || v.needsPassword}
                          onClick={() => act.mutate(() => startDbBackup(e, passwords[e]))}
                        >
                          {t("databases.backups.now")}
                        </Button>
                      </ExpanderRow>
                    </div>
                  );
                })}
              </Expander>
            </SettingsGroup>
          </>
        )}

        <JobsGroup jobs={jobs} />
        {lastExport && (
          <SettingsCard
            icon={<FluentIcon glyph={G.file} size={20} />}
            title={t("databases.page.lastExport")}
            description={lastExport}
          >
            <Button onClick={() => act.mutate(() => openFileFolder(lastExport))}>
              <FluentIcon glyph={G.folder} />
              {t("versions.tool.openFolder")}
            </Button>
          </SettingsCard>
        )}
      </div>
      <UnlockDialog
        engine={unlock}
        onClose={() => setUnlock(null)}
        onDone={(e, pw, remembered) => {
          if (!remembered) setPasswords((p) => ({ ...p, [e]: pw }));
          refresh();
        }}
      />
      <Confirm
        open={importTo !== null}
        onClose={() => setImportTo(null)}
        title={t("databases.import.title", { db: importTo?.db ?? "" })}
        description={
          importTo
            ? t("databases.import.description", { file: importTo.file, db: importTo.db, server: LABEL[importTo.engine] })
            : ""
        }
        confirm={t("databases.import.confirm")}
        onConfirm={() => {
          const target = importTo!;
          act.mutate(() => startDbImport(target.engine, target.db, target.file, passwords[target.engine]));
          setImportTo(null);
        }}
        canConfirm
        busy={false}
        done={false}
      >
        <p className="text-body text-fg-2">{t("databases.queued")}</p>
      </Confirm>
      <WipeDialog
        target={wipe}
        onClose={() => setWipe(null)}
        onConfirm={(backup) => {
          const target = wipe!;
          act.mutate(async () => {
            await startDbWipe(target.engine, target.db, target.drop, backup, passwords[target.engine]);
          });
        }}
      />
    </>
  );
}
