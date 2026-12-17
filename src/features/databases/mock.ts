// Sample data for `npm run dev`: the Bancos, MySQL and PostgreSQL screens
// (phases 8 and 12). Loaded by lib/mock.ts, only in a plain browser.
import { postgres, root, sitesView, svcState, UNHANDLED, wait, emptyRoot } from "../../lib/mock";

let passwordRemembered = false;
let mockUserPerDatabase = false;

export async function databasesMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_postgres_info":
      await wait(100);
      if (emptyRoot) return { version: null, major: null, postgis: null, cluster: null, clusterExists: false, port: 5433, log: "", passwordRemembered: false, running: false, windows: [], backups: [], migrations: [], defaultLocale: "pt-BR" };
      return {
        version: "18.7",
        major: 18,
        postgis: "3.7.0",
        cluster: `${root}\\data\\postgresql\\18`,
        clusterExists: true,
        port: 5433,
        log: `${root}\\data\\logs\\postgresql.log`,
        passwordRemembered: true,
        running: svcState.postgresql === "running",
        windows: postgres,
        backups: [
          { name: "20261130-150210", dir: `${root}\\data\\backup\\postgresql\\20261130-150210`, files: 5, bytes: 61_000_000, hasInventory: true },
        ],
        migrations: [
          {
            name: "20261130-141005-migrate",
            dir: `${root}\\data\\backup\\postgresql\\20261130-141005-migrate`,
            source: "127.0.0.1:5432",
            databases: ["store_local", "store_testing", "postgres"],
            restored: true,
            differences: [],
            notes: ["server_version: 17.11 -> 18.7", "store_local: extension postgis 3.6.2 -> 3.7.0"],
            tables: 64,
            rows: 412_337,
          },
        ],
        defaultLocale: "pt-BR",
      };
    case "get_databases": {
      await wait(150);
      const engine = (e: "mysql" | "postgresql", dbs: [string, number, number, string | null][]) => ({
        engine: e,
        installed: !emptyRoot,
        running: !emptyRoot && svcState[e] === "running",
        port: e === "mysql" ? 3306 : 5433,
        passwordRemembered: e === "postgresql" || passwordRemembered,
        needsPassword: e === "mysql" && !passwordRemembered && !args?.mysqlPassword,
        error: null,
        databases:
          emptyRoot || (e === "mysql" && !passwordRemembered && !args?.mysqlPassword)
            ? []
            : dbs.map(([name, bytes, tables, owner]) => ({ name, bytes, tables, owner })),
        sharedUser: {
          engine: e,
          name: "workbench",
          exists: true,
          remembered: true,
          allDatabases: e === "postgresql",
        },
        otherUsers:
          e === "mysql"
            ? [
                { name: "acme_shop_reports", hosts: ["127.0.0.1", "::1", "localhost"], superuser: false, owns: [] },
                { name: "clinic_qa", hosts: ["%"], superuser: false, owns: [] },
              ]
            : [{ name: "db", hosts: [], superuser: true, owns: ["store_testing"] }],
        backups: [
          { name: "20261124-091500", dir: `${root}\\data\\backup\\${e}\\20261124-091500`, files: 22, bytes: 41_000_000, hasInventory: true },
        ],
        backupsDir: `${root}\\data\\backup\\${e}`,
      });
      return {
        mysql: engine("mysql", [
          ["acme_shop", 48_000_000, 41, null],
          ["health_cms", 22_500_000, 38, null],
          ["bakery_cms", 9_100_000, 25, null],
          ["ledger", 71_300_000, 62, null],
          ["globex_casestudies", 12_800_000, 19, null],
        ]),
        postgresql: engine("postgresql", [
          ["store_local", 218_000_000, 48, "db"],
          ["store_testing", 26_000_000, 16, "db"],
          ["postgres", 7_900_000, 0, "postgres"],
        ]),
        projects: sitesView().map((s) => ({ name: s.name, folder: s.folder, hasEnv: true })),
        backupDays: 30,
        userPerDatabase: mockUserPerDatabase,
      };
    }
    case "set_db_user_per_database":
      mockUserPerDatabase = Boolean(args?.on);
      return null;
    case "get_db_user_password":
      return "Wb7Kq2Lm9Pz4Rt8Vw1Yb3Nc6";
    case "reset_db_user_password":
    case "grant_db_user_all":
    case "drop_db_user":
      await wait(400);
      return null;
    case "start_db_wipe":
      await wait(200);
      return null;
    case "unlock_databases":
      await wait(300);
      if (args?.remember) passwordRemembered = true;
      return null;
    case "plan_create_db": {
      await wait(300);
      const project = args?.project ? String(args.project) : null;
      const base = project?.split("\\").pop() ?? "";
      const name = (args?.name as string) || base.toLowerCase().replace(/[^a-z0-9]+/g, "_");
      const engine = args?.engine as "mysql" | "postgresql";
      const user = mockUserPerDatabase ? (args?.user as string) || name : "workbench";
      return {
        plan: {
          engine,
          project,
          database: name,
          user,
          shared: !mockUserPerDatabase,
          newUser: mockUserPerDatabase || engine === "postgresql",
          port: engine === "mysql" ? 3306 : 5433,
          problems: !name
            ? ["the name of the database is needed (or a project)"]
            : name === "ledger"
              ? ["the database ledger already exists"]
              : [],
        },
        envPath: project ? `${project}\\.env` : "",
        envExists: true,
        envHunks: [
          {
            old_start: 10,
            new_start: 10,
            lines: [
              { kind: "same", text: "LOG_LEVEL=debug" },
              { kind: "removed", text: "DB_CONNECTION=sqlite" },
              { kind: "added", text: `DB_CONNECTION=${engine === "mysql" ? "mysql" : "pgsql"}` },
              { kind: "added", text: "DB_HOST=127.0.0.1" },
              { kind: "added", text: `DB_PORT=${engine === "mysql" ? 3306 : 5433}` },
              { kind: "added", text: `DB_DATABASE=${name}` },
              { kind: "added", text: `DB_USERNAME=${user}` },
              { kind: "added", text: "DB_PASSWORD=********" },
              { kind: "same", text: "" },
            ],
          },
        ],
      };
    }
    case "apply_create_db": {
      await wait(600);
      const project = String(args?.project ?? "");
      const name = (args?.name as string) || (project.split("\\").pop() ?? "app").replace(/[^a-z0-9]+/gi, "_").toLowerCase();
      const engine = args?.engine as "mysql" | "postgresql";
      return {
        keys: [
          ["DB_CONNECTION", engine === "mysql" ? "mysql" : "pgsql"],
          ["DB_HOST", "127.0.0.1"],
          ["DB_PORT", engine === "mysql" ? "3306" : "5433"],
          ["DB_DATABASE", name],
          ["DB_USERNAME", mockUserPerDatabase ? (args?.user as string) || name : "workbench"],
          ["DB_PASSWORD", "x7Kq2Lm9Pz4Rt8Vw1Yb3Nc6D"],
        ],
        envWritten: Boolean(args?.writeEnv),
        envBackup: args?.writeEnv ? `${root}\\data\\backup\\20261130-151500-env\\${project.split("\\").pop()}.env` : null,
      };
    }
    case "check_project_connections":
      await wait(700);
      return sitesView().map((s, i) => ({
        project: s.name,
        folder: s.folder,
        connection: i % 4 === 3 ? "pgsql" : "mysql",
        result: (["ok", "ok", "remote", "refused", "no-env"] as const)[i % 5],
        detail: i % 5 === 3 ? "MySQL: mysql: ERROR 1045 (28000): Access denied for user 'app'@'localhost'" : null,
      }));
    case "get_sqlite_files": {
      await wait(150);
      if (emptyRoot) return { installed: false, files: [], backupDir: `${root}\\data\\backup\\sqlite`, backups: 0, lastBackup: null };
      const www = `${root}\\www`;
      const file = (project: string, relative: string, size: number, more: Record<string, unknown> = {}) => ({
        project,
        folder: `${www}\\${project}`,
        path: `${www}\\${project}\\${relative}`,
        relative,
        size,
        walSize: 0,
        fromEnv: false,
        relativeEnv: false,
        empty: false,
        outside: false,
        inUse: false,
        ...more,
      });
      return {
        installed: true,
        files: [
          file("blog", "database\\database.sqlite", 405_000, { fromEnv: true }),
          file("loja", "database\\database.sqlite", 86_016, { walSize: 32_800, inUse: true }),
          file("loja", "database\\testing.sqlite", 0, { empty: true }),
          file("painel", "prisma\\dev.db", 192_512, { fromEnv: true, relativeEnv: true }),
          { ...file("relatorios", "C:\\dados\\relatorios.db", 1_310_720, { fromEnv: true, outside: true }), path: "C:\\dados\\relatorios.db" },
        ],
        backupDir: `${root}\\data\\backup\\sqlite`,
        backups: 3,
        lastBackup: "20261209-181530-loja~database+database.sqlite",
      };
    }
    case "pick_sqlite_sql_file":
      return `${root}\\tmp\\loja.sql`;
    case "start_sqlite_backup":
    case "start_sqlite_export":
    case "start_sqlite_import":
    case "start_sqlite_wipe":
    case "open_sqlite_backups":
      await wait(300);
      return null;
    case "pick_sql_file":
      return `${root}\\tmp\\dump.sql`;
    case "pick_export_file":
      return `C:\\Users\\voce\\Documents\\${String(args?.db)}.sql`;
    case "start_db_import":
    case "start_db_export":
    case "start_db_backup":
    case "apply_postgres_init":
    case "set_postgres_port":
    case "install_postgis":
    case "postgres_remember_password":
    case "postgres_forget_password":
    case "set_postgres_password":
    case "postgres_backup":
    case "open_postgres_terminal":
    case "open_postgres_backups":
    case "open_db_backups":
    case "open_file_folder":
      await wait(300);
      return null;
    case "get_mysql_info":
      await wait(100);
      if (emptyRoot) return { data: { dir: `${root}\\data\\mysql\\8.4`, exists: false, version: null }, port: 3306, ini: `${root}\\etc\\mysql\\my.ini`, iniExists: false, iniOutdated: false, log: "", passwordRemembered: false, foreign: [], laragonStartsMysql: false, laragonData: null, backups: [] };
      return {
        data: { dir: `${root}\\data\\mysql\\8.4`, exists: true, version: "8.4.13.1" },
        port: 3306,
        ini: `${root}\\etc\\mysql\\my.ini`,
        iniExists: true,
        iniOutdated: false,
        log: `${root}\\data\\logs\\mysql.log`,
        passwordRemembered,
        foreign: [],
        laragonStartsMysql: true,
        laragonData: "C:\\laragon\\data\\mysql-8.4",
        backups: [
          { name: "20261124-091500", dir: `${root}\\data\\backup\\mysql\\20261124-091500`, files: 22, bytes: 41_000_000, hasInventory: true },
          { name: "20261124-083000-migrate", dir: `${root}\\data\\backup\\mysql\\20261124-083000-migrate`, files: 1, bytes: 98_000, hasInventory: false },
          { name: "20261124-081000-inventory-laragon-before", dir: `${root}\\data\\backup\\mysql\\20261124-081000-inventory-laragon-before`, files: 1, bytes: 120_000, hasInventory: true },
        ],
      };
    case "plan_mysql_migrate":
      await wait(300);
      return {
        source: "C:\\laragon\\data\\mysql-8.4",
        dest: `${root}\\data\\mysql\\8.4`,
        files: 503,
        bytes: 336_000_000,
        freeBytes: 41_300_000_000,
        sourceVersion: "8.4.3",
        targetVersion: "8.4.13.1",
        shutdown: { dir: "C:\\laragon\\data\\mysql-8.4", pidFiles: [], log: "C:\\laragon\\data\\mysql-8.4\\mysqld.log", logSaysRunning: false, clean: true },
        running: [],
        problems: [`${root}\\data\\mysql\\8.4 already exists (it is never overwritten)`],
      };
    case "apply_mysql_migrate":
      await wait(800);
      return { dest: `${root}\\data\\mysql\\8.4`, files: 503, bytes: 336_000_000, record: `${root}\\data\\backup\\mysql\\x-migrate\\files.json` };
    case "mysql_backup":
      await wait(1200);
      return { dir: `${root}\\data\\backup\\mysql\\20261124-160000`, dumps: [{ database: "ledger", file: "ledger.sql", bytes: 2_000_000 }], inventory: null };
    case "mysql_compare":
      await wait(1200);
      return [{ differences: [], notes: ["version: 8.4.3 -> 8.4.13"], schemas: 21, tables: 374, rows: 612_408 }, `${root}\\data\\backup\\mysql\\x-inventory-after\\inventory.json`];
    case "mysql_remember_password":
      passwordRemembered = true;
      return null;
    case "mysql_forget_password":
      passwordRemembered = false;
      return true;
    case "mysql_set_root_password":
    case "apply_mysql_init":
    case "open_mysql_terminal":
    case "open_mysql_config":
      return null;
    default:
      return UNHANDLED;
  }
}
