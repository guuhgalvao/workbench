//! Without `sqlite3`: the list, the targets, the reading of a script, the
//! messages and the guards of the swap. The CLI itself is in `real_tests`.

use super::*;
use crate::install::download::FolderTrash;
use crate::platform::junction;
use crate::testing::TestDir;
use std::os::windows::fs::OpenOptionsExt;

/// The first 100 bytes of a database of 4096-byte pages.
fn database(wal: bool) -> Vec<u8> {
    let mut b = vec![0u8; 100];
    b[..16].copy_from_slice(b"SQLite format 3\0");
    b[16] = 0x10;
    b[18] = if wal { 2 } else { 1 };
    b[59] = 1;
    b
}

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

struct World {
    t: TestDir,
    l: Layout,
    trash: FolderTrash,
}

impl World {
    fn new(tag: &str) -> World {
        let t = TestDir::new(tag);
        let l = t.layout();
        fs::create_dir_all(l.www_dir()).unwrap();
        fs::create_dir_all(l.apps_dir()).unwrap();
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };
        World { t, l, trash }
    }

    fn project(&self, name: &str, env: Option<&str>) -> PathBuf {
        let dir = self.l.www_dir().join(name);
        fs::create_dir_all(&dir).unwrap();
        if let Some(env) = env {
            fs::write(dir.join(".env"), env).unwrap();
        }
        dir
    }

    fn one(&self, spec: &str) -> SqliteFile {
        find(&self.l, spec, &self.t.path).unwrap()
    }
}

#[test]
fn the_header_tells_a_database_from_the_rest() {
    let t = TestDir::new("sqlite-header");
    let p = t.path.join("a.db");
    let mut b = database(true);
    b[55] = 3; // largest root page: auto-vacuum on
    b[71] = 7;
    put(&p, &b);
    let Content::Database(h) = content(&p).unwrap() else {
        panic!("a database");
    };
    assert_eq!(
        (
            h.page_size,
            h.wal,
            h.encoding,
            h.auto_vacuum,
            h.application_id
        ),
        (4096, true, 1, 1, 7)
    );
    put(&p, b"");
    assert_eq!(content(&p).unwrap(), Content::Empty);
    put(&p, b"not a database, even with a .db name");
    assert_eq!(content(&p).unwrap(), Content::Other);
}

#[test]
fn lists_the_env_and_the_search_without_touching_a_file() {
    let w = World::new("sqlite-list");
    let loja = w.project("loja", Some("DB_CONNECTION=sqlite\n"));
    put(&loja.join(r"database\database.sqlite"), &database(false));
    put(&loja.join(r"database\testing.sqlite"), b"");
    put(&loja.join(r"database\database.sqlite-wal"), b"wal");
    // Left out: hidden, dependencies, a venv, too deep, not SQLite.
    put(&loja.join(r".tmp\copy.db"), &database(false));
    put(&loja.join(r"node_modules\x\y.db"), &database(false));
    put(&loja.join(r"env\pyvenv.cfg"), b"home = x");
    put(&loja.join(r"env\z.db"), &database(false));
    put(&loja.join(r"a\b\c\deep.db"), &database(false));
    put(&loja.join("Thumbs.db"), b"thumbnails");
    put(&loja.join("empty.db"), b"");
    let app = w.l.apps_dir().join("api");
    put(&app.join(r"prisma\dev.db"), &database(true));

    let before = fs::read(loja.join(r"database\database.sqlite")).unwrap();
    let all = list(&w.l).unwrap();
    let names: Vec<String> = all
        .iter()
        .map(|f| format!("{}:{}", f.project, f.relative))
        .collect();
    assert_eq!(
        names,
        [
            r"api:prisma\dev.db",
            r"loja:database\database.sqlite",
            r"loja:database\testing.sqlite",
        ]
    );
    let main = &all[1];
    assert!(main.from_env && !main.outside && !main.relative_env);
    assert_eq!(main.companions, ["-wal"]);
    assert_eq!(main.wal_size, 3);
    assert!(all[2].empty);
    assert_eq!(
        fs::read(loja.join(r"database\database.sqlite")).unwrap(),
        before
    );
    assert!(loja.join(r"database\database.sqlite-wal").is_file());
}

#[test]
fn a_database_outside_its_project_is_only_read() {
    let w = World::new("sqlite-outside");
    let elsewhere = w.t.path.join("elsewhere");
    put(&elsewhere.join("far.sqlite"), &database(false));
    put(&elsewhere.join("near.sqlite"), &database(false));
    // By `..` in the .env.
    w.project(
        "dots",
        Some("DB_CONNECTION=sqlite\nDB_DATABASE=../../../elsewhere/far.sqlite\n"),
    );
    // Through a junction of the project that leads out of the roots.
    let linked = w.project(
        "linked",
        Some("DB_CONNECTION=sqlite\nDB_DATABASE=out/near.sqlite\n"),
    );
    junction::switch(&linked.join("out"), &elsewhere).unwrap();
    // Not files.
    w.project(
        "memory",
        Some("DB_CONNECTION=sqlite\nDB_DATABASE=:memory:\n"),
    );
    w.project("built", Some("DB_CONNECTION=sqlite\nDB_DATABASE=${X}.db\n"));
    w.project("mysql", Some("DB_CONNECTION=mysql\nDB_DATABASE=loja\n"));

    let all = list(&w.l).unwrap();
    assert_eq!(all.len(), 2, "{all:?}");
    for f in &all {
        assert!(f.outside && f.relative_env, "{f:?}");
        let err = delete(&w.l, None, f, &w.trash).unwrap_err();
        assert!(err.to_string().contains("only backup and export"), "{err}");
        assert!(f.path.is_file());
    }
    assert!(elsewhere.join("far.sqlite").is_file());
    assert!(!w.trash.dir.exists());
}

#[test]
fn a_target_is_a_path_a_project_or_a_file_of_it() {
    let w = World::new("sqlite-find");
    let loja = w.project("loja", None);
    put(&loja.join(r"database\a.sqlite"), &database(false));
    put(&loja.join(r"database\b.sqlite"), &database(false));
    let api = w.project("api", None);
    put(&api.join("api.db"), &database(false));
    put(&w.t.path.join("stray.db"), &database(false));

    assert_eq!(w.one("api").relative, "api.db");
    assert_eq!(
        w.one("LOJA:database/b.sqlite").relative,
        r"database\b.sqlite"
    );
    let full = loja.join(r"database\a.sqlite");
    assert_eq!(
        w.one(&full.to_string_lossy()).relative,
        r"database\a.sqlite"
    );
    let two = find(&w.l, "loja", &w.t.path).unwrap_err().to_string();
    assert!(two.contains(r"loja:database\a.sqlite"), "{two}");
    for bad in ["nothing", "stray.db"] {
        assert!(find(&w.l, bad, &w.t.path).is_err(), "{bad}");
    }
    // A new file only inside a project.
    let new = loja.join(r"database\new.sqlite");
    let f = find_or_new(&w.l, &new.to_string_lossy(), &w.t.path).unwrap();
    assert!(f.missing && f.project == "loja");
    assert!(find_or_new(&w.l, "stray-new.db", &w.t.path).is_err());
}

#[test]
fn delete_takes_the_companions_and_refuses_a_held_file() {
    let w = World::new("sqlite-delete");
    let loja = w.project("loja", None);
    let db = loja.join("x.sqlite");
    put(&db, &database(true));
    put(&loja.join("x.sqlite-wal"), b"wal");
    put(&loja.join("x.sqlite-shm"), b"shm");
    let f = w.one("loja");

    // Open without sharing the delete, as SQLite does on Windows.
    let held = fs::File::options()
        .read(true)
        .share_mode(3)
        .open(&db)
        .unwrap();
    let err = delete(&w.l, None, &f, &w.trash).unwrap_err();
    assert!(err.to_string().contains("in use"), "{err}");
    assert!(db.is_file() && loja.join("x.sqlite-wal").is_file());
    assert_eq!(fs::read_dir(&loja).unwrap().count(), 3, "nothing was left");
    drop(held);

    let out = delete(&w.l, None, &f, &w.trash).unwrap();
    assert_eq!(out, Changed::default());
    assert_eq!(fs::read_dir(&loja).unwrap().count(), 0);
    let holder = fs::read_dir(&w.trash.dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    for name in ["x.sqlite", "x.sqlite-wal", "x.sqlite-shm"] {
        assert!(holder.join(name).is_file(), "{name}");
    }
}

fn refused(script: &str) -> Option<(usize, &'static str)> {
    scan_script(script.as_bytes())
        .unwrap()
        .map(|r| (r.line, r.what))
}

#[test]
fn dot_commands_attach_and_vacuum_into_are_refused() {
    for (script, line) in [
        (".shell calc\n", 1),
        ("\u{feff}.read x.sql\n", 1),
        ("SELECT 1;\n  .output out.txt\n", 2),
        ("SELECT 'a';\n.system dir\n", 2),
        ("# it's a comment of the shell\n.shell calc\n", 2),
        ("/* open\n*/\n.load x\n", 3),
        ("SELECT 1; -- 'x\n.once f\n", 2),
    ] {
        assert_eq!(refused(script).map(|r| r.0), Some(line), "{script:?}");
    }
    assert_eq!(refused("attach 'x.db' as y;"), Some((1, "ATTACH")));
    assert_eq!(
        refused("SELECT 1; VACUUM main\nINTO 'copy.db';"),
        Some((2, "VACUUM INTO"))
    );
    assert!(refused("SELECT 1;\0").is_some());
    assert_eq!(
        refused("SELECT 1;\n\u{1a}\nSELECT 2;").map(|r| r.0),
        Some(2)
    );
    // The same words as text, and what a .dump writes.
    for script in [
        "INSERT INTO t VALUES('a\n.shell x');\n",
        "INSERT INTO t VALUES('it''s\n.attach');\n",
        "CREATE TABLE [a.b](\"x\n.y\" TEXT);\n",
        "/*\n.shell\n*/ SELECT 1;\n",
        "INSERT INTO t VALUES('attach', 'vacuum into');\n",
        "VACUUM;\nINSERT INTO t VALUES(1);\n",
        "PRAGMA foreign_keys=OFF;\nBEGIN TRANSACTION;\nCOMMIT;\n",
    ] {
        assert_eq!(refused(script), None, "{script:?}");
    }
}

#[test]
fn the_messages_of_sqlite3_lose_the_data() {
    let secret = "s3cret";
    for (stderr, expected) in [
        (
            "Runtime error near line 5: UNIQUE constraint failed: t.id (19)\n",
            "Runtime error near line 5: UNIQUE constraint failed: t.id (19)",
        ),
        (
            "Parse error near line 2: near \"s3cret\": syntax error\n  INSERT s3cret;\n",
            "Parse error near line 2: SQL error",
        ),
        (
            "Parse error near line 3: unrecognized token: \"'s3cret\"\n",
            "Parse error near line 3: SQL error",
        ),
        (
            "Parse error near line 1: no such column: s3cret\n",
            "Parse error near line 1: SQL error",
        ),
        ("Error: database is locked\n", "Error: database is locked"),
    ] {
        let got = safe_error(stderr);
        assert_eq!(got, expected);
        assert!(!got.contains(secret));
    }
}

#[test]
fn only_a_database_inside_the_folder_leaves_with_the_project() {
    let w = World::new("sqlite-delete-project");
    let dir = w.project("lite", Some("DB_CONNECTION=sqlite\n"));
    assert_eq!(env_file_inside(&dir), None, "no file yet");
    put(&dir.join(r"database\database.sqlite"), b"");
    assert_eq!(
        env_file_inside(&dir).as_deref(),
        Some(r"database\database.sqlite")
    );
    put(&w.t.path.join("far.sqlite"), &database(false));
    fs::write(
        dir.join(".env"),
        "DB_CONNECTION=sqlite\nDB_DATABASE=../../../far.sqlite\n",
    )
    .unwrap();
    assert_eq!(env_file_inside(&dir), None, "it stays");
}
