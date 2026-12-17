//! With the `sqlite3` of sqlite.org, in a temporary folder:
//! `$env:WB_SQLITE_BIN = <version folder>; cargo test -p workbench-core
//! real_sqlite -- --ignored`.

use super::*;
use crate::install::download::{FolderTrash, sha256_file};
use crate::testing::TestDir;
use std::io::Write;
use std::process::Child;

struct World {
    t: TestDir,
    l: Layout,
    trash: FolderTrash,
    exe: PathBuf,
    shell: RealShell,
}

fn world(tag: &str) -> World {
    let bin = std::env::var("WB_SQLITE_BIN").expect("WB_SQLITE_BIN = the version folder");
    let exe = Path::new(&bin).join("sqlite3.exe");
    let t = TestDir::new(tag);
    let l = t.layout();
    fs::create_dir_all(l.www_dir()).unwrap();
    let shell = RealShell::with_exe(&l, exe.clone()).unwrap();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    World {
        t,
        l,
        trash,
        exe,
        shell,
    }
}

impl World {
    /// A folder with an apostrophe, a space and non-ASCII letters.
    fn project(&self) -> PathBuf {
        let dir = self.l.www_dir().join("João's shop");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sql(&self, db: &Path, sql: &str) -> String {
        let out = std::process::Command::new(&self.exe)
            .args(["-batch", "-bail"])
            .arg(db)
            .arg(sql)
            .env("HOME", &self.t.path)
            .env("USERPROFILE", &self.t.path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Another process with the database open, until its input closes.
    fn holder(&self, db: &Path, sql: &str) -> Child {
        let mut child = std::process::Command::new(&self.exe)
            .args(["-batch", "-interactive"])
            .arg(db)
            .env("HOME", &self.t.path)
            .env("USERPROFILE", &self.t.path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.as_mut().unwrap();
        writeln!(input, "{sql}\n.print ready").unwrap();
        input.flush().unwrap();
        let out = child.stdout.take().unwrap();
        use std::io::BufRead;
        for line in std::io::BufReader::new(out).lines() {
            if line.unwrap().contains("ready") {
                break;
            }
        }
        child
    }

    fn file(&self, relative: &str) -> SqliteFile {
        let spec = format!("João's shop:{relative}");
        find(&self.l, &spec, &self.t.path).unwrap()
    }
}

const ROWS: &str = "CREATE TABLE t(id INTEGER PRIMARY KEY, a TEXT, b BLOB);\
    INSERT INTO t VALUES(1,'x'||char(10)||'.y'||char(13)||char(10)||'z \\ ''q''',x'00ff0a0d1a');\
    INSERT INTO t VALUES(2,'João ✓ 漢',zeroblob(3000));\
    INSERT INTO t VALUES(3,'',NULL);\
    INSERT INTO t VALUES(5,'a'||char(26)||'b'||char(27)||char(13)||'c',NULL);";
const HASH: &str = "SELECT group_concat(id||':'||coalesce(hex(a),'-')||':'||coalesce(hex(b),'-'),';') \
    FROM (SELECT * FROM t ORDER BY id);";

#[test]
#[ignore]
fn real_sqlite_backup_and_export_leave_the_file_and_its_wal() {
    let w = world("real-sqlite-wal");
    let db = w.project().join("data.sqlite");
    w.sql(&db, "PRAGMA journal_mode=WAL;");
    w.sql(&db, ROWS);
    // A process that dies leaves its -wal behind.
    let mut child = w.holder(
        &db,
        "PRAGMA wal_autocheckpoint=0; INSERT INTO t VALUES(4,'wal',NULL);",
    );
    child.kill().unwrap();
    child.wait().unwrap();
    let wal = files::companion(&db, "-wal");
    assert!(fs::metadata(&wal).unwrap().len() > 0);
    let before = (sha256_file(&db).unwrap(), sha256_file(&wal).unwrap());

    let f = w.file("data.sqlite");
    let b = backup(&w.l, &w.shell, &f).unwrap();
    assert_eq!(w.sql(&b.file, "SELECT count(*) FROM t;"), "5");
    let out = w.t.path.join("out.sql");
    export(&w.shell, &f, &out).unwrap();
    assert!(fs::read_to_string(&out).unwrap().contains("'wal'"));
    assert!(export(&w.shell, &f, &out).is_err(), "never written over");
    assert_eq!(
        (sha256_file(&db).unwrap(), sha256_file(&wal).unwrap()),
        before
    );

    // In use by another process: backup still works, writing is refused.
    let mut child = w.holder(&db, "BEGIN IMMEDIATE; INSERT INTO t VALUES(5,'open',NULL);");
    let b = backup(&w.l, &w.shell, &w.file("data.sqlite")).unwrap();
    assert_eq!(w.sql(&b.file, "SELECT count(*) FROM t;"), "5");
    let err = delete(&w.l, None, &w.file("data.sqlite"), &w.trash).unwrap_err();
    assert!(err.to_string().contains("in use"), "{err}");
    assert!(db.is_file() && wal.is_file());
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
#[ignore]
fn real_sqlite_round_trip_and_a_sqliterc_that_is_not_read() {
    let w = world("real-sqlite-trip");
    let db = w.project().join("data.sqlite");
    w.sql(&db, ROWS);
    // Read by sqlite3 from HOME unless another init file is given.
    fs::write(
        w.l.tmp_dir().join(r"sqlite\.sqliterc"),
        ".mode box\n.headers on\n.print FROM-THE-RC\n",
    )
    .unwrap();
    let out = w.t.path.join("out.sql");
    export(&w.shell, &w.file("data.sqlite"), &out).unwrap();
    assert!(!fs::read_to_string(&out).unwrap().contains("FROM-THE-RC"));

    // Into a file that does not exist yet.
    let new = w.project().join("copy.sqlite");
    let target = find_or_new(&w.l, &new.to_string_lossy(), &w.t.path).unwrap();
    let done = import(&w.l, &w.shell, &target, &out, true, &w.trash).unwrap();
    assert_eq!(done, Changed::default());
    assert_eq!(w.sql(&new, HASH), w.sql(&db, HASH));

    // Over an existing one, which goes to the trash with a backup first.
    let more = w.t.path.join("more.sql");
    fs::write(
        &more,
        "SELECT 'a row';\nINSERT INTO t VALUES(9,'new',NULL);\n",
    )
    .unwrap();
    let done = import(
        &w.l,
        &w.shell,
        &w.file("copy.sqlite"),
        &more,
        true,
        &w.trash,
    )
    .unwrap();
    assert!(done.backup.unwrap().is_file());
    assert_eq!(w.sql(&new, "SELECT count(*) FROM t;"), "5");
    let left: Vec<String> = fs::read_dir(w.project())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
}

#[test]
#[ignore]
fn real_sqlite_import_refuses_what_reaches_outside() {
    let w = world("real-sqlite-safe");
    let dir = w.project();
    let db = dir.join("data.sqlite");
    w.sql(&db, ROWS);
    let before = sha256_file(&db).unwrap();
    let target = w.t.path.join("stolen").to_string_lossy().replace('\\', "/");
    let scripts = [
        format!(".shell echo x > {target}"),
        format!(".system echo x > {target}"),
        format!(".output {target}\nSELECT 1;"),
        format!(".once {target}\nSELECT 1;"),
        ".load nothing".to_string(),
        format!("ATTACH '{target}' AS y; CREATE TABLE y.t(a);"),
        format!("SELECT writefile('{target}','x');"),
        "SELECT load_extension('nothing');".to_string(),
        format!("VACUUM INTO '{target}';"),
        format!("SELECT edit('x', 'cmd /c echo x > {target}');"),
        format!("SELECT readfile('{target}');"),
    ];
    for script in &scripts {
        let sql = w.t.path.join("bad.sql");
        fs::write(&sql, format!("{script}\n")).unwrap();
        let f = w.file("data.sqlite");
        let done = import(&w.l, &w.shell, &f, &sql, false, &w.trash);
        assert!(done.is_err(), "{script}");
        assert!(!w.t.path.join("stolen").exists(), "{script}");
        assert_eq!(sha256_file(&db).unwrap(), before, "{script}");
        // `-safe` alone also stops it: the reading of the script is a second
        // door.
        if !script.starts_with("SELECT readfile") {
            let scratch = w.t.path.join("scratch.db");
            let reply = w
                .shell
                .run(Call {
                    db: &scratch,
                    flags: &["-safe"],
                    command: None,
                    stdin: Some(fs::File::open(&sql).unwrap()),
                    stdout: None,
                })
                .unwrap();
            assert!(!reply.ok, "-safe let through: {script}");
            assert!(!w.t.path.join("stolen").exists(), "{script}");
        }
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "no copy was left");
}

#[test]
#[ignore]
fn real_sqlite_a_failed_import_changes_nothing_and_says_no_data() {
    let w = world("real-sqlite-fail");
    let db = w.project().join("data.sqlite");
    w.sql(&db, ROWS);
    let before = sha256_file(&db).unwrap();
    for bad in [
        "INSERT INTO t VALUES(1,'MARKER-1',NULL);",
        "INSERT INTO t VALUES(10, MARKER_2, NULL);",
        "INSERT INTO t VALUES(10,'a',NULL) MARKER_3;",
        "INSERT INTO t VALUES(10,'MARKER-4",
    ] {
        let sql = w.t.path.join("bad.sql");
        fs::write(
            &sql,
            format!("BEGIN;\nINSERT INTO t VALUES(8,'ok',NULL);\nCOMMIT;\n{bad}\n"),
        )
        .unwrap();
        let f = w.file("data.sqlite");
        let err = import(&w.l, &w.shell, &f, &sql, false, &w.trash)
            .unwrap_err()
            .to_string();
        assert!(!err.contains("MARKER"), "{err}");
        assert!(err.contains("line"), "{err}");
        assert_eq!(sha256_file(&db).unwrap(), before);
        assert_eq!(fs::read_dir(w.project()).unwrap().count(), 1);
    }
}

#[test]
#[ignore]
fn real_sqlite_empty_keeps_the_settings_and_takes_the_wal() {
    let w = world("real-sqlite-empty");
    let db = w.project().join("data.sqlite");
    w.sql(
        &db,
        "PRAGMA page_size=8192; PRAGMA auto_vacuum=2; PRAGMA application_id=-5;\
         VACUUM; PRAGMA journal_mode=WAL; PRAGMA user_version=3;",
    );
    w.sql(&db, ROWS);
    let mut child = w.holder(
        &db,
        "PRAGMA wal_autocheckpoint=0; INSERT INTO t VALUES(4,'wal',NULL);",
    );
    child.kill().unwrap();
    child.wait().unwrap();

    let done = empty(&w.l, &w.shell, &w.file("data.sqlite"), true, &w.trash).unwrap();
    assert_eq!(w.sql(&done.backup.unwrap(), "SELECT count(*) FROM t;"), "5");
    assert_eq!(
        w.sql(
            &db,
            "SELECT count(*) FROM sqlite_schema; PRAGMA page_size; PRAGMA auto_vacuum;\
             PRAGMA application_id; PRAGMA journal_mode; PRAGMA user_version;"
        )
        .replace("\r\n", "\n"),
        "0\n8192\n2\n-5\nwal\n0"
    );
    let holder = fs::read_dir(&w.trash.dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.is_dir() && p.join("data.sqlite").is_file())
        .unwrap();
    assert!(holder.join("data.sqlite-wal").is_file());

    // An empty file is already empty; its backup works.
    let zero = w.project().join("zero.sqlite");
    fs::write(&zero, b"").unwrap();
    let f = w.file("zero.sqlite");
    assert!(empty(&w.l, &w.shell, &f, false, &w.trash).is_err());
    backup(&w.l, &w.shell, &f).unwrap();
    delete(&w.l, Some(&w.shell), &f, &w.trash).unwrap();
    assert!(!zero.exists());
}
