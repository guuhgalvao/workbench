//! The screen "Bancos" with a real MySQL (2026-12-01), ignored by default:
//!
//! ```powershell
//! $env:WB_MYSQL_BIN = 'C:\workbench\bin\mysql\current'
//! cargo test -p workbench-core real_mysql -- --ignored --nocapture
//! ```
//!
//! The binaries are only run: a new data folder (`--initialize-insecure`)
//! in a fake root, a server on a high port (47306), stopped at the end.

use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::db::mysql_client::Client;
use crate::db::{self, Admin};
use crate::platform::exec::RealRunner;
use crate::platform::secret::{self, Password, Secret};
use crate::testing::TestDir;

const PORT: u16 = 47306;

fn client<'a>(base: &Path, user: &str, password: Option<&'a Password>) -> Client<'a> {
    Client {
        bin: base.join("bin"),
        port: PORT,
        user: user.into(),
        password,
        runner: &RealRunner,
    }
}

/// The test server. Killing `mysqld` would leave the server its monitor
/// started on Windows: it is shut down by `mysqladmin` (root has no
/// password in this data folder), and only then killed if still there.
struct Server {
    child: Child,
    base: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = Command::new(self.base.join(r"bin\mysqladmin.exe"))
            .args(["--no-defaults", "-uroot", "-h127.0.0.1"])
            .arg(format!("-P{PORT}"))
            .arg("shutdown")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
#[ignore = "needs WB_MYSQL_BIN (a MySQL 8.4 folder); starts a server on 47306"]
fn real_mysql_shared_user_empty_and_drop() {
    let Some(base) = std::env::var_os("WB_MYSQL_BIN").map(PathBuf::from) else {
        eprintln!("WB_MYSQL_BIN not set");
        return;
    };
    let t = TestDir::new("mysql-real-dbtools");
    let l = t.layout();
    let data = t.path.join("mysql-data");
    let mysqld = base.join(r"bin\mysqld.exe");
    let st = Command::new(&mysqld)
        .arg("--no-defaults")
        .arg("--initialize-insecure")
        .arg(format!("--basedir={}", base.display()))
        .arg(format!("--datadir={}", data.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success(), "mysqld --initialize-insecure");
    let _server = Server {
        child: Command::new(&mysqld)
            .arg("--no-defaults")
            .arg(format!("--basedir={}", base.display()))
            .arg(format!("--datadir={}", data.display()))
            .arg(format!("--port={PORT}"))
            .arg("--bind-address=127.0.0.1")
            .arg("--mysqlx=OFF")
            .arg("--console")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
        base: base.clone(),
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while TcpStream::connect(("127.0.0.1", PORT)).is_err() {
        assert!(Instant::now() < deadline, "MySQL did not open {PORT}");
        std::thread::sleep(Duration::from_millis(300));
    }
    let root = client(&base, "root", None);
    let admin = Admin::Mysql(&root);
    // A database from before (made by root), and a user from before on '%'.
    root.execute_input(
        "CREATE DATABASE antigo;\nCREATE TABLE antigo.t (a int);\n\
         CREATE USER 'velho'@'%' IDENTIFIED BY 'Velho-1234';\n",
    )
    .unwrap();
    // The user of Workbench, created with the first database.
    let first = db::CreateRequest {
        project: None,
        database: Some("loja"),
        user: None,
        per_database: false,
    };
    let plan = db::plan_create(&admin, &l, &first).unwrap();
    assert!(plan.ready() && plan.new_user, "{plan:?}");
    let pw = db::apply_create(&admin, &l, &plan).unwrap();
    assert_eq!(
        secret::recall_for(&l, Secret::MysqlApp)
            .unwrap()
            .unwrap()
            .as_str(),
        pw.as_str()
    );
    // A second database: the same user, no new password.
    let second = db::CreateRequest {
        database: Some("blog"),
        ..first
    };
    let p2 = db::plan_create(&admin, &l, &second).unwrap();
    assert!(p2.ready() && !p2.new_user, "{p2:?}");
    assert_eq!(
        db::apply_create(&admin, &l, &p2).unwrap().as_str(),
        pw.as_str()
    );
    let ws = client(&base, db::SHARED_USER, Some(&pw));
    ws.execute_input(
        "CREATE TABLE loja.items (id int PRIMARY KEY, name varchar(20));\n\
         INSERT INTO loja.items VALUES (1, 'a');\n\
         CREATE VIEW loja.v AS SELECT * FROM loja.items;\n\
         CREATE TABLE blog.posts (id int);\n",
    )
    .unwrap();
    // A user of its own.
    let own = db::CreateRequest {
        project: None,
        database: Some("outro"),
        user: None,
        per_database: true,
    };
    let p3 = db::plan_create(&admin, &l, &own).unwrap();
    assert_eq!(p3.user, "outro");
    let own_pw = db::apply_create(&admin, &l, &p3).unwrap();
    let o = client(&base, "outro", Some(&own_pw));
    o.execute_input("CREATE TABLE outro.t (a int);\n").unwrap();
    assert!(
        o.execute_input("CREATE TABLE loja.nope (a int);\n")
            .is_err()
    );

    // Emptied: no table or view; the user of Workbench still creates in it.
    let bk = db::backup_one(&admin, &l, "loja", &|_| {}).unwrap();
    assert!(fs::read_dir(&bk).unwrap().count() > 0);
    db::empty_database(&admin, "loja").unwrap();
    let left = root
        .query("SELECT count(*) FROM information_schema.tables WHERE table_schema = 'loja'")
        .unwrap();
    assert_eq!(left[0][0], "0");
    let cs = root
        .query("SELECT DEFAULT_COLLATION_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = 'loja'")
        .unwrap();
    assert_eq!(cs[0][0], "utf8mb4_unicode_ci");
    ws.execute_input("CREATE TABLE loja.again (a int);\n")
        .unwrap();

    // Dropped; the schemas of the server are refused.
    db::drop_database(&admin, "blog").unwrap();
    assert!(!db::list(&admin).unwrap().iter().any(|d| d.name == "blog"));
    assert!(db::drop_database(&admin, "mysql").is_err());
    assert!(db::empty_database(&admin, "sys").is_err());

    // The user of Workbench reaches every database, also one from before.
    assert!(db::shared_user(&admin, &l).unwrap().all_databases);
    ws.execute_input("INSERT INTO antigo.t VALUES (1);\nCREATE DATABASE nova_pelo_app;\n")
        .unwrap();
    // The other users, on all their hosts; dropped.
    let others = db::other_users(&admin).unwrap();
    let names: Vec<&str> = others.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names, ["outro", "velho"]);
    assert_eq!(others[0].hosts.len(), 3);
    db::drop_user(&admin, "outro").unwrap();
    db::drop_user(&admin, "velho").unwrap();
    assert!(db::other_users(&admin).unwrap().is_empty());
    assert!(db::drop_user(&admin, "root").is_err());
    assert!(db::drop_user(&admin, db::SHARED_USER).is_err());

    // A new password for the user of Workbench.
    db::reset_shared_password(&admin, &l).unwrap();
    assert!(ws.execute_input("SELECT 1;\n").is_err());
    let new = secret::recall_for(&l, Secret::MysqlApp).unwrap().unwrap();
    client(&base, db::SHARED_USER, Some(&new))
        .execute_input("SELECT 1;\n")
        .unwrap();
}
