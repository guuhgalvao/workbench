// MySQL (phase 8), PostgreSQL and Bancos (phase 12).
import { call, type Job, on } from "../../lib/api";
import type { ExternalService } from "../dashboard/api";
import type { Hunk } from "../php/api";

export type DataState = { dir: string; exists: boolean; version: string | null };

export type BackupView = {
  name: string;
  dir: string;
  files: number;
  bytes: number;
  hasInventory: boolean;
};

export type MysqlInfo = {
  data: DataState;
  port: number;
  ini: string;
  iniExists: boolean;
  iniOutdated: boolean;
  log: string;
  passwordRemembered: boolean;
  foreign: string[];
  laragonStartsMysql: boolean;
  laragonData: string | null;
  backups: BackupView[];
};

export type ShutdownCheck = {
  dir: string;
  pidFiles: string[];
  log: string | null;
  logSaysRunning: boolean;
  clean: boolean;
};

export type MysqlMigratePlan = {
  source: string;
  dest: string;
  files: number;
  bytes: number;
  freeBytes: number;
  sourceVersion: string | null;
  targetVersion: string | null;
  shutdown: ShutdownCheck;
  running: string[];
  problems: string[];
};

export type MigrateOutcome = { dest: string; files: number; bytes: number; record: string };

export type Comparison = {
  differences: string[];
  notes: string[];
  schemas: number;
  tables: number;
  rows: number;
};

export type BackupOutcome = {
  dir: string;
  dumps: { database: string; file: string; bytes: number }[];
  inventory: string | null;
};

export const getMysqlInfo = () => call<MysqlInfo>("get_mysql_info");
export const planMysqlMigrate = (from: string | null) =>
  call<MysqlMigratePlan>("plan_mysql_migrate", { from });
export const applyMysqlMigrate = (from: string | null) =>
  call<MigrateOutcome>("apply_mysql_migrate", { from });
export const applyMysqlInit = () => call<string>("apply_mysql_init");
export const mysqlBackup = (password: string | null, remember: boolean) =>
  call<BackupOutcome>("mysql_backup", { password, remember });
export const mysqlCompare = (before: string, password: string | null) =>
  call<[Comparison, string]>("mysql_compare", { before, password });
export const mysqlRememberPassword = (password: string) =>
  call<void>("mysql_remember_password", { password });
export const mysqlForgetPassword = () => call<boolean>("mysql_forget_password");
export const mysqlSetRootPassword = (current: string | null, next: string, remember: boolean) =>
  call<void>("mysql_set_root_password", { current, new: next, remember });
export const openMysqlTerminal = () => call<void>("open_mysql_terminal");
export const openMysqlConfig = () => call<void>("open_mysql_config");
/** Progress of the copy of the MySQL data. */
export const onMigrateProgress = (cb: (p: { done: number; total: number }) => void) =>
  on<{ done: number; total: number }>("mysql-migrate-progress", cb);

export type MigrationView = {
  name: string;
  dir: string;
  source: string | null;
  databases: string[];
  restored: boolean;
  /** `null` until restored. */
  differences: string[] | null;
  notes: string[];
  tables: number;
  rows: number;
};

export type PostgresInfo = {
  version: string | null;
  major: number | null;
  postgis: string | null;
  cluster: string | null;
  clusterExists: boolean;
  port: number;
  log: string;
  passwordRemembered: boolean;
  running: boolean;
  windows: ExternalService[];
  backups: BackupView[];
  migrations: MigrationView[];
  defaultLocale: string;
};

export const getPostgresInfo = () => call<PostgresInfo>("get_postgres_info");
export const applyPostgresInit = (password: string, remember: boolean, locale: string | null) =>
  call<string>("apply_postgres_init", { password, remember, locale });
export const setPostgresPort = (port: number) => call<void>("set_postgres_port", { port });
export const installPostgis = () => call<string>("install_postgis");
export const postgresRememberPassword = (password: string) =>
  call<void>("postgres_remember_password", { password });
export const postgresForgetPassword = () => call<boolean>("postgres_forget_password");
export const setPostgresPassword = (current: string | null, next: string, remember: boolean) =>
  call<void>("set_postgres_password", { current, new: next, remember });
export const postgresBackup = (password: string | null, remember: boolean) =>
  call<string>("postgres_backup", { password, remember });
export const openPostgresTerminal = (migrate: boolean) => call<void>("open_postgres_terminal", { migrate });
export const openPostgresBackups = (dir: string | null) => call<void>("open_postgres_backups", { dir });

export type Engine = "mysql" | "postgresql";

/** A SQLite file of a project (phase 21); the sizes in bytes. */
export type SqliteFile = {
  project: string;
  folder: string;
  path: string;
  /** Below the folder of the project; the whole path when outside it. */
  relative: string;
  size: number;
  walSize: number;
  fromEnv: boolean;
  relativeEnv: boolean;
  empty: boolean;
  /** Not inside its project: only backup and export. */
  outside: boolean;
  inUse: boolean;
};

export type SqliteView = {
  installed: boolean;
  files: SqliteFile[];
  backupDir: string;
  backups: number;
  lastBackup: string | null;
};

export const getSqliteFiles = () => call<SqliteView>("get_sqlite_files");
export const openSqliteBackups = () => call<void>("open_sqlite_backups");
export const pickSqliteSqlFile = () => call<string | null>("pick_sqlite_sql_file");
export const startSqliteBackup = (path: string) => call<unknown>("start_sqlite_backup", { path });
export const startSqliteExport = (path: string, file: string) => call<unknown>("start_sqlite_export", { path, file });
export const startSqliteImport = (path: string, file: string, backup: boolean) =>
  call<unknown>("start_sqlite_import", { path, file, backup });
export const startSqliteWipe = (path: string, drop: boolean, backup: boolean) =>
  call<unknown>("start_sqlite_wipe", { path, drop, backup });

export type DbInfo = { name: string; bytes: number; tables: number; owner: string | null };

export type EngineView = {
  engine: Engine;
  installed: boolean;
  running: boolean;
  port: number;
  passwordRemembered: boolean;
  needsPassword: boolean;
  error: string | null;
  databases: DbInfo[];
  /** The user of Workbench on this server (one user for all the databases). */
  sharedUser: SharedUser | null;
  /** The other users (of a database, or from before). */
  otherUsers: OtherUser[];
  backups: BackupView[];
  backupsDir: string;
};

export type SharedUser = {
  engine: Engine;
  name: string;
  exists: boolean;
  remembered: boolean;
  /** Every database, the existing and the future ones. */
  allDatabases: boolean;
};

/** MySQL: `hosts`; PostgreSQL: `superuser` and the databases it `owns`. */
export type OtherUser = { name: string; hosts: string[]; superuser: boolean; owns: string[] };

export type ProjectRef = { name: string; folder: string; hasEnv: boolean };

export type DatabasesView = {
  mysql: EngineView;
  postgresql: EngineView;
  projects: ProjectRef[];
  backupDays: number;
  /** A user for each new database, instead of the user of Workbench. */
  userPerDatabase: boolean;
};

export type CreatePlan = {
  engine: Engine;
  project: string | null;
  database: string;
  user: string;
  /** The user of Workbench, not one of this database. */
  shared: boolean;
  /** The user is created now (with a generated password). */
  newUser: boolean;
  port: number;
  problems: string[];
};

export type CreateView = { plan: CreatePlan; envPath: string; envExists: boolean; envHunks: Hunk[] };

export type CreateOutcome = { keys: [string, string][]; envWritten: boolean; envBackup: string | null };

/** `dbtools::ProjectCheck`: no value of the .env, only the result. */
export type ProjectCheck = {
  project: string;
  folder: string;
  connection: string;
  result: "ok" | "refused" | "no-database" | "remote" | "other-port" | "no-env" | "incomplete" | "error";
  detail: string | null;
};

/** The passwords typed on the screen (only in memory); `null`: the remembered one. */
export type DbPasswords = { mysql: string | null; postgresql: string | null };

export const getDatabases = (p: DbPasswords) =>
  call<DatabasesView>("get_databases", { mysqlPassword: p.mysql, postgresPassword: p.postgresql });
export const unlockDatabases = (engine: Engine, password: string, remember: boolean) =>
  call<void>("unlock_databases", { engine, password, remember });
export const planCreateDb = (
  engine: Engine,
  project: string | null,
  name: string | null,
  user: string | null,
  password: string | null,
) => call<CreateView>("plan_create_db", { engine, project, name, user, password });
export const applyCreateDb = (
  engine: Engine,
  project: string | null,
  name: string | null,
  user: string | null,
  writeEnv: boolean,
  password: string | null,
) => call<CreateOutcome>("apply_create_db", { engine, project, name, user, writeEnv, password });
export const startDbImport = (engine: Engine, db: string, file: string, password: string | null) =>
  call<Job>("start_db_import", { engine, db, file, password });
export const startDbExport = (engine: Engine, db: string, file: string, password: string | null) =>
  call<Job>("start_db_export", { engine, db, file, password });
export const startDbBackup = (engine: Engine, password: string | null) =>
  call<Job>("start_db_backup", { engine, password });
export const startDbWipe = (engine: Engine, db: string, drop: boolean, backup: boolean, password: string | null) =>
  call<Job>("start_db_wipe", { engine, db, drop, backup, password });
export const setDbUserPerDatabase = (on: boolean) => call<void>("set_db_user_per_database", { on });
export const getDbUserPassword = (engine: Engine) => call<string | null>("get_db_user_password", { engine });
export const resetDbUserPassword = (engine: Engine, password: string | null) =>
  call<void>("reset_db_user_password", { engine, password });
export const grantDbUserAll = (engine: Engine, password: string | null) =>
  call<void>("grant_db_user_all", { engine, password });
export const dropDbUser = (engine: Engine, name: string, password: string | null) =>
  call<void>("drop_db_user", { engine, name, password });
export const pickSqlFile = () => call<string | null>("pick_sql_file");
export const pickExportFile = (db: string) => call<string | null>("pick_export_file", { db });
export const checkProjectConnections = () => call<ProjectCheck[]>("check_project_connections");
export const openDbBackups = (engine: Engine, dir: string | null) => call<void>("open_db_backups", { engine, dir });
export const openFileFolder = (file: string) => call<void>("open_file_folder", { file });
