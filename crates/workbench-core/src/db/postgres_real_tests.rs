//! Tests with a real PostgreSQL (phase 12), ignored by default:
//!
//! ```powershell
//! $env:WB_PG_BIN = '<root>\bin\postgresql\postgresql-18.7-windows-x64'
//! cargo test -p workbench-core real_postgres -- --ignored --nocapture
//! ```
//!
//! On high ports only (47432 the Workbench server, 47433 the "other"
//! server that plays the PostgreSQL 17 of Windows), in a fake root.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::appsettings;
use crate::db;
use crate::db::postgres_client::{self as pgc, Client};
use crate::db::postgres_data;
use crate::install::download::{FolderTrash, NoProgress, Tools};
use crate::layout::Layout;
use crate::platform::exec::RealRunner;
use crate::platform::secret::Password;
use crate::platform::winproc;
use crate::services::WorkbenchServices;
use crate::services::supervisor::{Policy, Supervisor};
use crate::testing::TestDir;
use crate::tools::postgres;

const PORT: u16 = 47432;
const SOURCE_PORT: u16 = 47433;

fn pg_bin() -> Option<PathBuf> {
    std::env::var_os("WB_PG_BIN").map(PathBuf::from)
}

/// A copy of the real version in `bin\postgresql` (bin, lib and share;
/// a junction would not be the folder `current` points to), with `current`.
fn link_version(l: &Layout, real: &Path) {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for e in fs::read_dir(from).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                copy(&p, &to.join(e.file_name()));
            } else {
                fs::copy(&p, to.join(e.file_name())).unwrap();
            }
        }
    }
    let dest = l.postgres_dir().join(real.file_name().unwrap());
    for sub in ["bin", "lib", "share"] {
        copy(&real.join(sub), &dest.join(sub));
    }
    crate::install::current::switch(&l.postgres_current_link(), &dest).unwrap();
}

fn client<'a>(bin: &Path, port: u16, user: &str, pw: Option<&'a Password>) -> Client<'a> {
    Client {
        bin: bin.join("bin"),
        host: "127.0.0.1".into(),
        port,
        user: user.into(),
        password: pw,
        runner: &RealRunner,
    }
}

/// The "other" server: a cluster made with trust on the loopback (like the
/// PostgreSQL 17 of this PC), run apart from the supervisor.
struct Source {
    child: Child,
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = winproc::pg_signal(self.child.id(), winproc::PG_SIGINT);
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = self.child.kill();
    }
}

fn start_source(bin: &Path, dir: &Path) -> Source {
    let out = Command::new(bin.join(r"bin\initdb.exe"))
        .args(["-D", &dir.to_string_lossy(), "-U", "postgres", "-E", "UTF8"])
        .args([
            "--locale=C",
            "--lc-messages=C",
            "--auth=trust",
            "--no-instructions",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "initdb of the source: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let child = Command::new(bin.join(r"bin\postgres.exe"))
        .args(postgres::server_args(dir, SOURCE_PORT))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while std::net::TcpStream::connect(("127.0.0.1", SOURCE_PORT)).is_err() {
        assert!(Instant::now() < deadline, "the source did not start");
        std::thread::sleep(Duration::from_millis(300));
    }
    Source { child }
}

#[test]
#[ignore = "needs a real PostgreSQL in WB_PG_BIN"]
fn real_postgres_init_service_migration_and_stop() {
    let Some(bin) = pg_bin() else {
        return;
    };
    let t = TestDir::new("pg-real");
    let l = t.layout();
    link_version(&l, &bin);
    let mut s = appsettings::AppSettings::default();
    s.services.postgresql.port = PORT;
    appsettings::save(&l, &s).unwrap();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let tools = Tools {
        fetcher: &crate::install::download::DirFetcher {
            dir: t.path.join("server"),
        },
        trash: &trash,
        progress: &NoProgress,
    };

    // 1. initdb with the password set without the network.
    let pw = Password::new("Wb-Test-Pass-123".into());
    let plan = postgres_data::plan_init(&l, None).unwrap();
    assert!(plan.ready(), "{:?}", plan.problems);
    let dir = postgres_data::apply_init(&l, &plan, &pw, &tools, &RealRunner).unwrap();
    assert_eq!(postgres::data_major(&dir), Some(plan.major));
    let hba = fs::read_to_string(dir.join("pg_hba.conf")).unwrap();
    assert!(!hba.contains("trust"));

    // 2. The supervisor runs it on the loopback.
    let sup = Supervisor::new(
        Box::new(WorkbenchServices::new(l.clone())),
        l.logs_dir(),
        Arc::new(FolderTrash {
            dir: t.path.join("trash"),
        }),
        Policy::default(),
        Box::new(|_| {}),
    )
    .unwrap();
    let st = sup.start("postgresql").unwrap();
    assert!(st.state.is_active(), "{st:?}");
    let pid = sup.status_of("postgresql").pid.expect("pid");
    // Only the loopback.
    let listens: Vec<String> = winproc::tcp_listeners()
        .unwrap()
        .into_iter()
        .filter(|x| x.pid == pid)
        .map(|x| x.addr.to_string())
        .collect();
    assert!(!listens.is_empty());
    assert!(
        listens.iter().all(|a| a == "127.0.0.1" || a == "::1"),
        "{listens:?}"
    );

    // 3. SCRAM: the right password works, a wrong one and none do not.
    let c = client(&bin, PORT, "postgres", Some(&pw));
    assert!(pgc::can_connect(&c).unwrap());
    let bad = Password::new("wrong-password-1".into());
    assert!(!pgc::can_connect(&client(&bin, PORT, "postgres", Some(&bad))).unwrap());
    assert!(!pgc::can_connect(&client(&bin, PORT, "postgres", None)).unwrap());
    let kind = c
        .query("SELECT left(rolpassword, 14) FROM pg_authid WHERE rolname = 'postgres'")
        .unwrap();
    assert_eq!(kind[0][0], "SCRAM-SHA-256$");

    // The backends started by the postmaster are in the Job.
    let kids = winproc::descendants(pid).unwrap();
    assert!(!kids.is_empty(), "the postmaster has children");
    for k in &kids {
        assert!(sup.in_job(*k), "child {k} not in the Job");
    }

    // 4. The migration of another server, with an inventory before and after.
    let src_dir = t.path.join("source-data");
    let source = start_source(&bin, &src_dir);
    let sc = client(&bin, SOURCE_PORT, "postgres", None);
    sc.execute_input(
        "postgres",
        // The superuser of the other server has its own password (as the
        // PG 17 of the PC): the one of Workbench must survive globals.sql.
        "ALTER ROLE postgres PASSWORD 'Source-Pass-1234';\n\
         CREATE ROLE app LOGIN PASSWORD 'App-Pass-1234';\n\
         CREATE DATABASE shop OWNER app;\n",
    )
    .unwrap();
    sc.execute_input(
        "shop",
        "CREATE TABLE public.items (id serial PRIMARY KEY, name text, price numeric(10,2), at timestamptz DEFAULT now(), f float8);\n\
         INSERT INTO public.items (name, price, f) SELECT 'item ' || g, g * 1.5, g / 3.0 FROM generate_series(1, 500) g;\n\
         CREATE VIEW public.cheap AS SELECT * FROM public.items WHERE price < 10;\n\
         CREATE FUNCTION public.twice(int) RETURNS int LANGUAGE sql AS 'SELECT $1 * 2';\n\
         ALTER TABLE public.items OWNER TO app;\n",
    )
    .unwrap();
    // With PostGIS in the version (wb postgres postgis install), a table of
    // points, like the databases of a project with geographic data.
    let postgis = crate::tools::postgis::installed(&bin).is_some();
    let mut rows = 500;
    if postgis {
        sc.execute_input(
            "shop",
            "CREATE EXTENSION postgis;\nCREATE EXTENSION unaccent;\n\
             CREATE TABLE public.places (id serial PRIMARY KEY, name text, geom geometry(Point, 4326));\n\
             INSERT INTO public.places (name, geom) VALUES ('Sao Paulo', ST_SetSRID(ST_MakePoint(-46.6333, -23.5505), 4326)), \
             ('Rio', ST_SetSRID(ST_MakePoint(-43.1729, -22.9068), 4326)), ('Recife', ST_SetSRID(ST_MakePoint(-34.877, -8.0476), 4326));\n\
             CREATE INDEX places_geom ON public.places USING gist (geom);\n\
             ALTER TABLE public.places OWNER TO app;\n",
        )
        .unwrap();
        rows += 3;
    }
    let (mdir, set) = pgc::migrate_dump(&sc, &l, &|_| {}).unwrap();
    assert!(set.globals.is_some());
    assert!(set.dumps.iter().any(|d| d.database == "shop"));
    drop(source);
    let out = pgc::migrate_restore(&c, &mdir, &|_| {}).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let cmp = out.comparison.unwrap();
    assert!(cmp.differences.is_empty(), "{:?}", cmp.differences);
    assert_eq!(cmp.rows, rows);
    if postgis {
        let r = c
            .query_in(
                "shop",
                "SELECT ST_AsText(ST_SnapToGrid(ST_Transform(geom, 3857), 1)), unaccent('São') FROM places WHERE name = 'Rio'",
            )
            .unwrap();
        assert!(r[0][0].starts_with("POINT(-4805985 -2620752"), "{:?}", r[0]);
        assert_eq!(r[0][1], "Sao");
        let ext = c
            .query_in(
                "shop",
                "SELECT extversion FROM pg_extension WHERE extname = 'postgis'",
            )
            .unwrap();
        assert!(ext[0][0].starts_with("3."), "{ext:?}");
    }
    // The password of postgres stays the one of Workbench.
    assert!(pgc::can_connect(&c).unwrap());
    // The role of the project keeps its password (SCRAM, from the dump).
    let app_pw = Password::new("App-Pass-1234".into());
    let app = Client {
        user: "app".into(),
        password: Some(&app_pw),
        ..client(&bin, PORT, "app", None)
    };
    assert_eq!(
        app.query_in("shop", "SELECT count(*) FROM items").unwrap()[0][0],
        "500"
    );
    // Restoring again is refused (nothing is replaced).
    assert!(pgc::migrate_restore(&c, &mdir, &|_| {}).is_err());

    // 5. A backup of the Workbench server.
    let b = pgc::backup(&c, &l, &[], &|_| {}).unwrap();
    assert!(
        b.set
            .dumps
            .iter()
            .any(|d| d.database == "shop" && d.bytes > 0)
    );
    assert!(b.set.inventory.is_some());

    // 6. The new password, as a verifier.
    let pw2 = Password::new("Wb-Test-Pass-456".into());
    pgc::set_password(&c, "postgres", &pw2).unwrap();
    assert!(!pgc::can_connect(&c).unwrap());
    assert!(pgc::can_connect(&client(&bin, PORT, "postgres", Some(&pw2))).unwrap());

    // 6b. The screen "Bancos": a database and a user for a project, its
    // .env, the check of the connection, an export and an import.
    let c2 = client(&bin, PORT, "postgres", Some(&pw2));
    let admin = db::Admin::Postgres(&c2);
    let project = t.path.join(r"www\loja-nova");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join(".env"),
        "APP_NAME=Loja\nDB_CONNECTION=sqlite\n",
    )
    .unwrap();
    let for_project = db::CreateRequest {
        project: Some(&project),
        database: None,
        user: None,
        per_database: false,
    };
    // By default, the user of Workbench (created the first time).
    let plan = db::plan_create(&admin, &l, &for_project).unwrap();
    assert!(plan.ready(), "{:?}", plan.problems);
    assert_eq!(
        (plan.database.as_str(), plan.user.as_str(), plan.new_user),
        ("loja_nova", db::SHARED_USER, true)
    );
    let made = db::apply_create(&admin, &l, &plan).unwrap();
    assert!(!db::plan_create(&admin, &l, &for_project).unwrap().ready());
    // A database without a project: the same user, its password remembered.
    let alone = db::CreateRequest {
        project: None,
        database: Some("sem_projeto"),
        user: None,
        per_database: false,
    };
    let p2 = db::plan_create(&admin, &l, &alone).unwrap();
    assert!(p2.ready() && !p2.new_user, "{p2:?}");
    assert_eq!(
        db::apply_create(&admin, &l, &p2).unwrap().as_str(),
        made.as_str()
    );
    let ws = Client {
        user: db::SHARED_USER.into(),
        password: Some(&made),
        ..client(&bin, PORT, "x", None)
    };
    assert_eq!(
        ws.query_in("sem_projeto", "SELECT current_user").unwrap()[0][0],
        db::SHARED_USER
    );
    // A name is needed without a project.
    let none = db::CreateRequest {
        project: None,
        database: None,
        user: None,
        per_database: false,
    };
    assert!(!db::plan_create(&admin, &l, &none).unwrap().ready());
    // A user of its own (the option).
    let own = db::CreateRequest {
        project: None,
        database: Some("com_usuario"),
        user: None,
        per_database: true,
    };
    let p3 = db::plan_create(&admin, &l, &own).unwrap();
    assert_eq!((p3.user.as_str(), p3.new_user), ("com_usuario", true));
    let own_pw = db::apply_create(&admin, &l, &p3).unwrap();
    assert_ne!(own_pw.as_str(), made.as_str());
    // A new password for the user of Workbench: the old one stops.
    db::reset_shared_password(&admin, &l).unwrap();
    assert!(!pgc::can_connect(&ws).unwrap());
    let made =
        crate::platform::secret::recall_for(&l, crate::platform::secret::Secret::PostgresApp)
            .unwrap()
            .unwrap();
    let env_plan = db::plan_env(&project, &db::env_keys(&plan, &made)).unwrap();
    db::apply_env(&l, &env_plan).unwrap();
    let servers = db::Servers {
        mysql: None,
        postgres: Some((bin.join("bin"), PORT)),
    };
    let checks = db::check_projects(
        &[("loja-nova".into(), project.clone())],
        &servers,
        &RealRunner,
    );
    assert_eq!(checks[0].result, "ok", "{:?}", checks[0].detail);
    let listed = db::list(&admin).unwrap();
    let shop = listed.iter().find(|d| d.name == "shop").unwrap();
    // items, and places with PostGIS (not its spatial_ref_sys).
    assert_eq!(shop.tables, 1 + u64::from(postgis));
    assert!(shop.bytes > 0);
    let out = db::export_name(&t.path, "shop");
    let ex = db::export(&admin, "shop", &out, &db::Quiet).unwrap();
    assert!(ex.bytes > 0);
    assert!(db::export(&admin, "shop", &out, &db::Quiet).is_err());
    let im = db::import(&admin, "loja_nova", &out, &db::Quiet).unwrap();
    assert_eq!(im.bytes, ex.bytes);
    assert_eq!(
        c2.query_in("loja_nova", "SELECT count(*) FROM public.items")
            .unwrap()[0][0],
        "500"
    );
    // The imported table belongs to the owner of the database.
    assert_eq!(
        c2.query_in(
            "loja_nova",
            "SELECT tableowner FROM pg_tables WHERE tablename = 'items'"
        )
        .unwrap()[0][0],
        db::SHARED_USER
    );
    // Emptied: no table, view or function left; its extensions back.
    let bk = db::backup_one(&admin, &l, "loja_nova", &|_| {}).unwrap();
    assert!(bk.join("loja_nova.dump").is_file(), "{}", bk.display());
    c2.execute_input(
        "loja_nova",
        "CREATE SCHEMA extra; CREATE TABLE extra.t (a int);\n",
    )
    .unwrap();
    db::empty_database(&admin, "loja_nova").unwrap();
    let left = c2
        .query_in(
            "loja_nova",
            "SELECT coalesce(string_agg(n.nspname || '.' || c.relname || ':' || c.relkind::text, ',' ORDER BY 1), '') \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg\\_toast%' \
             AND c.relkind IN ('r', 'p', 'v', 'm', 'S', 'f') \
             AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid AND d.deptype = 'e')",
        )
        .unwrap();
    assert_eq!(
        left.first()
            .and_then(|r| r.first())
            .map(String::as_str)
            .unwrap_or(""),
        ""
    );
    let schemas = c2
        .query_in(
            "loja_nova",
            "SELECT string_agg(nspname, ',' ORDER BY nspname) FROM pg_namespace WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'",
        )
        .unwrap();
    assert_eq!(schemas[0][0], "public");
    if postgis {
        let ext = c2
            .query_in(
                "loja_nova",
                "SELECT string_agg(extname, ',' ORDER BY extname) FROM pg_extension",
            )
            .unwrap();
        assert_eq!(ext[0][0], "plpgsql,postgis,unaccent");
    }
    // The owner of the database still creates in public.
    let ws = Client {
        user: db::SHARED_USER.into(),
        password: Some(&made),
        ..client(&bin, PORT, "x", None)
    };
    ws.execute_input("loja_nova", "CREATE TABLE public.again (a int);\n")
        .unwrap();
    // Dropped; the databases of the server are refused.
    db::drop_database(&admin, "sem_projeto").unwrap();
    assert!(
        !db::list(&admin)
            .unwrap()
            .iter()
            .any(|d| d.name == "sem_projeto")
    );
    assert!(db::drop_database(&admin, "postgres").is_err());
    assert!(db::empty_database(&admin, "template1").is_err());
    assert!(db::drop_database(&admin, "nao_existe").is_err());

    // The user of Workbench reaches every database (a superuser), also the
    // ones it did not create.
    assert!(db::shared_user(&admin, &l).unwrap().all_databases);
    assert_eq!(
        ws.query_in("shop", "SELECT count(*) FROM public.items")
            .unwrap()[0][0],
        "500"
    );
    // The other users: app (the owner of shop) and com_usuario. Dropping
    // app gives shop and its tables to the user of Workbench.
    let others: Vec<String> = db::other_users(&admin)
        .unwrap()
        .into_iter()
        .map(|u| u.name)
        .collect();
    assert!(others.contains(&"app".to_string()), "{others:?}");
    assert!(others.contains(&"com_usuario".to_string()));
    assert!(
        !others
            .iter()
            .any(|u| u == "postgres" || u == db::SHARED_USER)
    );
    db::drop_user(&admin, "app").unwrap();
    assert_eq!(
        c2.query("SELECT pg_get_userbyid(datdba) FROM pg_database WHERE datname = 'shop'")
            .unwrap()[0][0],
        db::SHARED_USER
    );
    assert_eq!(
        c2.query_in(
            "shop",
            "SELECT tableowner FROM pg_tables WHERE tablename = 'items'"
        )
        .unwrap()[0][0],
        db::SHARED_USER
    );
    assert!(db::drop_user(&admin, "postgres").is_err());
    assert!(db::drop_user(&admin, db::SHARED_USER).is_err());
    // An import that fails stops and says where.
    let bad = t.path.join("bad.sql");
    fs::write(
        &bad,
        "CREATE TABLE ok1 (a int);\nSELECT nope FROM nowhere;\nCREATE TABLE ok2 (a int);\n",
    )
    .unwrap();
    let e = db::import(&admin, "loja_nova", &bad, &db::Quiet).unwrap_err();
    assert!(e.to_string().contains("nowhere"), "{e}");
    // The custom format of pg_dump goes through pg_restore.
    let custom = mdir.join("shop.dump");
    assert_eq!(db::dump_kind(&custom).unwrap(), db::DumpKind::PgCustom);

    // 7. The clean stop: the fast shutdown signal, no force.
    let stop = sup.stop("postgresql").unwrap();
    assert!(stop.was_running && !stop.forced, "{stop:?}");
    let log = fs::read_to_string(l.logs_dir().join("postgresql.log")).unwrap();
    assert!(log.contains(postgres::SHUT_DOWN), "{log}");
    assert!(postgres_data::running_postgres(&dir).is_none());
    for k in kids {
        assert!(
            !winproc::processes_named("postgres.exe")
                .unwrap()
                .iter()
                .any(|(p, _)| *p == k),
            "child {k} still running"
        );
    }
}
