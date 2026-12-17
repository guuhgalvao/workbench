use super::*;
use crate::platform::exec::Output;
use crate::testing::TestDir;
use std::sync::Mutex;

/// Answers like `mysql.exe` / `mysqldump.exe` for a fixed server, and
/// records what it was given.
/// Arguments, environment and standard input of a call.
type Call = (Vec<String>, Vec<(String, String)>, String);

struct FakeServer {
    calls: Mutex<Vec<Call>>,
    rows_t1: u64,
}

fn ok(stdout: &str) -> Result<Output> {
    Ok(Output {
        code: 0,
        stdout: stdout.into(),
        stderr: String::new(),
    })
}

impl Runner for FakeServer {
    fn run(&self, exe: &Path, args: &[String], env: &[(String, String)]) -> Result<Output> {
        self.calls
            .lock()
            .unwrap()
            .push((args.to_vec(), env.to_vec(), String::new()));
        if exe.ends_with("mysqldump.exe") {
            let file = args
                .iter()
                .find_map(|a| a.strip_prefix("--result-file="))
                .unwrap();
            fs::write(file, "-- dump\n").unwrap();
            return ok("");
        }
        let sql = args
            .iter()
            .find_map(|a| a.strip_prefix("--execute="))
            .unwrap_or("");
        if env.iter().all(|(k, _)| k != "MYSQL_PWD") && !sql.starts_with("SELECT 1") {
            return Ok(Output {
                code: 1,
                stdout: String::new(),
                stderr: "ERROR 1045 (28000): Access denied for user 'root'@'localhost'".into(),
            });
        }
        if sql.starts_with("SELECT 1") {
            return ok("1\n");
        }
        if sql.starts_with("SELECT @@version,") {
            return ok(
                "8.4.3\tMySQL Community Server - GPL\tC:\\laragon\\data\\mysql-8.4\\\t1\tutf8mb4\tutf8mb4_0900_ai_ci\tONLY_FULL_GROUP_BY\t*,,\t3306\t0.0.0.0\t1\n",
            );
        }
        if sql.starts_with("SELECT @@version_with_update") {
            return Ok(Output {
                code: 1,
                stdout: String::new(),
                stderr: "ERROR 1193 (HY000): Unknown system variable".into(),
            });
        }
        if sql.contains("FROM mysql.user") {
            return ok("root\tlocalhost\tcaching_sha2_password\n");
        }
        if sql.contains("information_schema.schemata") {
            return ok("api-x\nempty_db\n");
        }
        if sql.contains("information_schema.tables") {
            return ok(
                "api-x\tt1\tBASE TABLE\tInnoDB\napi-x\tt`2\tBASE TABLE\tInnoDB\napi-x\tv1\tVIEW\t\n",
            );
        }
        if sql.contains("information_schema.routines") {
            return ok("api-x\t2\n");
        }
        if sql.contains("information_schema.triggers") || sql.contains("information_schema.events")
        {
            return ok("");
        }
        if sql.contains("UNION ALL") {
            assert!(sql.contains("`api-x`.`t``2`"), "{sql}");
            return ok(&format!("0\t{}\n1\t5\n", self.rows_t1));
        }
        if sql.starts_with("CHECKSUM TABLE") {
            return ok("api-x.t1\t111\napi-x.t`2\t222\n");
        }
        if sql.contains("information_schema.statistics") {
            return ok("");
        }
        panic!("unexpected SQL {sql}");
    }

    fn file_version(&self, _: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }

    fn run_input(
        &self,
        _exe: &Path,
        args: &[String],
        env: &[(String, String)],
        input: &str,
    ) -> Result<Output> {
        self.calls
            .lock()
            .unwrap()
            .push((args.to_vec(), env.to_vec(), input.to_string()));
        ok("")
    }
}

fn client<'a>(srv: &'a FakeServer, pw: Option<&'a Password>) -> Client<'a> {
    Client {
        bin: PathBuf::from(r"C:\fake\bin"),
        port: 47306,
        user: "root".into(),
        password: pw,
        runner: srv,
    }
}

#[test]
fn inventory_compare_and_backup() {
    let srv = FakeServer {
        calls: Mutex::new(Vec::new()),
        rows_t1: 10,
    };
    let pw = Password::new("p'w".into());
    let c = client(&srv, Some(&pw));
    let inv = inventory(&c, &|_| {}).unwrap();
    assert_eq!(inv.server["version"], "8.4.3");
    assert!(!inv.server.contains_key("version_with_update"));
    assert_eq!(inv.schemas.len(), 2);
    let s = &inv.schemas[0];
    assert_eq!(s.name, "api-x");
    assert_eq!(s.views, ["v1"]);
    assert_eq!(s.routines, 2);
    assert_eq!(s.tables[0].rows, 10);
    assert_eq!(s.tables[1].name, "t`2");
    assert_eq!(s.tables[1].checksum.as_deref(), Some("222"));
    assert_eq!(inv.table_count(), 2);
    assert_eq!(inv.row_count(), 15);
    assert!(inv.schemas[1].tables.is_empty());

    // The password only in the environment, never in the arguments.
    for (args, env, _) in srv.calls.lock().unwrap().iter() {
        assert!(!args.iter().any(|a| a.contains("p'w")), "{args:?}");
        assert!(env.iter().any(|(k, v)| k == "MYSQL_PWD" && v == "p'w"));
    }

    // Compare: the same data, and then other rows.
    let same = compare(&inv, &inv);
    assert!(same.differences.is_empty() && same.notes.is_empty());
    let mut after = inv.clone();
    after.server.insert("version".into(), "8.4.13".into());
    after.schemas[0].tables[0].rows = 9;
    after.schemas[0].tables[0].checksum = Some("999".into());
    after.schemas.pop();
    let cmp = compare(&inv, &after);
    assert_eq!(cmp.notes, ["version: 8.4.3 -> 8.4.13"]);
    assert!(
        cmp.differences
            .contains(&"api-x.t1: 10 rows before, 9 after".to_string())
    );
    assert!(
        cmp.differences
            .iter()
            .any(|d| d.contains("checksum 111 before, 999 after"))
    );
    assert!(
        cmp.differences
            .contains(&"database empty_db is missing".to_string())
    );

    // Backup: one file per database, and the inventory.
    let t = TestDir::new("mysql-backup");
    let l = t.layout();
    let out = backup(&c, &l, &[], &|_| {}).unwrap();
    assert!(out.dir.starts_with(l.backup_dir().join("mysql")));
    let files: Vec<String> = out
        .dumps
        .iter()
        .map(|d| d.file.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, ["api-x.sql", "empty_db.sql"]);
    let inv2 = load_inventory(out.inventory.as_ref().unwrap()).unwrap();
    assert_eq!(inv2.schemas, inv.schemas);
    // The folder works as well as the file (what `wb mysql inventory` prints).
    assert_eq!(load_inventory(&out.dir).unwrap().schemas, inv.schemas);
    assert_eq!(list_backups(&l), std::slice::from_ref(&out.dir));
    assert!(backup(&c, &l, &["nope".into()], &|_| {}).is_err());
}

#[test]
fn the_root_password_goes_on_the_standard_input() {
    let srv = FakeServer {
        calls: Mutex::new(Vec::new()),
        rows_t1: 0,
    };
    let c = client(&srv, None);
    assert!(can_connect(&c).unwrap());
    assert!(matches!(c.schemas(), Err(Error::Service { .. })));
    set_root_password(&c, &Password::new(r"it's\new".into())).unwrap();
    let calls = srv.calls.lock().unwrap();
    let (args, env, input) = calls.last().unwrap();
    assert!(args.contains(&"--skip-password".to_string()));
    assert!(env.is_empty());
    assert_eq!(
        input,
        "ALTER USER 'root'@'localhost' IDENTIFIED BY 'it''s\\\\new';\n"
    );
    assert!(!args.iter().any(|a| a.contains("new")));
}
