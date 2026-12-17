use super::*;

fn plan(engine: Engine, shared: bool, new_user: bool) -> CreatePlan {
    CreatePlan {
        engine,
        project: None,
        database: "loja".into(),
        user: if shared {
            SHARED_USER.into()
        } else {
            "loja".into()
        },
        shared,
        new_user,
        port: 1,
        problems: Vec::new(),
    }
}

#[test]
fn create_sql_for_the_user_of_workbench_and_one_of_its_own() {
    let pw = Password::new("Abc'1\\xyz9".into());
    // MySQL: the user of Workbench exists: the database, and every
    // database for it (again: it costs nothing).
    let s = create_sql(&plan(Engine::Mysql, true, false), None).unwrap();
    assert!(s.starts_with("CREATE DATABASE `loja` CHARACTER SET utf8mb4"));
    assert!(!s.contains("CREATE USER"));
    assert!(!s.contains("ON `loja`.*"));
    assert_eq!(
        s.matches("GRANT ALL PRIVILEGES ON *.* TO 'workbench'@")
            .count(),
        3
    );
    assert!(!s.contains("GRANT OPTION"));
    // A user of its own: created on the three hosts, the password
    // escaped, only this database.
    let s = create_sql(&plan(Engine::Mysql, false, true), Some(&pw)).unwrap();
    assert_eq!(s.matches("CREATE USER 'loja'@").count(), 3);
    assert!(s.contains("IDENTIFIED BY 'Abc''1\\\\xyz9'"));
    assert_eq!(
        s.matches("GRANT ALL PRIVILEGES ON `loja`.* TO 'loja'@")
            .count(),
        3
    );
    assert!(!s.contains("*.*"));
    // PostgreSQL: the role only as a verifier; the user of Workbench is
    // a superuser, one of its own not.
    let s = create_sql(&plan(Engine::Postgres, true, true), Some(&pw)).unwrap();
    assert!(s.contains("CREATE ROLE \"workbench\" LOGIN PASSWORD 'SCRAM-SHA-256$"));
    assert!(s.contains("ALTER ROLE \"workbench\" SUPERUSER CREATEDB;"));
    assert!(!s.contains("Abc"));
    assert!(s.ends_with("CREATE DATABASE \"loja\" OWNER \"workbench\" ENCODING 'UTF8';\n"));
    let s = create_sql(&plan(Engine::Postgres, false, true), Some(&pw)).unwrap();
    assert!(s.contains("CREATE ROLE \"loja\" LOGIN PASSWORD"));
    assert!(!s.contains("SUPERUSER"));
    let s = create_sql(&plan(Engine::Postgres, true, false), None).unwrap();
    assert!(!s.contains("CREATE ROLE"));
}

#[test]
fn emptying_drops_the_schemas_and_brings_the_extensions_back() {
    let s = pg_empty_sql(
        &["extra".into(), "public".into(), "tiger".into()],
        &[
            ("postgis".into(), "public".into()),
            ("postgis_tiger_geocoder".into(), "tiger".into()),
        ],
        "workbench",
    );
    assert!(s.starts_with("SET lock_timeout = '15s';\nBEGIN;\n"));
    for x in ["extra", "public", "tiger"] {
        assert!(s.contains(&format!("DROP SCHEMA \"{x}\" CASCADE;\n")));
    }
    assert!(s.contains("CREATE SCHEMA public AUTHORIZATION pg_database_owner;\n"));
    let postgis = s
        .find("CREATE EXTENSION IF NOT EXISTS \"postgis\" SCHEMA \"public\"")
        .unwrap();
    let tiger = s
        .find("CREATE SCHEMA \"tiger\" AUTHORIZATION \"workbench\";")
        .unwrap();
    let geocoder = s
        .find("\"postgis_tiger_geocoder\" SCHEMA \"tiger\"")
        .unwrap();
    assert!(postgis < tiger && tiger < geocoder);
    // The schema extra had no extension: it is not made again.
    assert!(!s.contains("CREATE SCHEMA \"extra\""));
    assert!(s.ends_with("COMMIT;\n"));
}

#[test]
fn the_databases_of_the_server_are_left_alone() {
    assert!(is_system_database(Engine::Postgres, "postgres"));
    assert!(is_system_database(Engine::Postgres, "template1"));
    assert!(is_system_database(Engine::Mysql, "mysql"));
    assert!(is_system_database(Engine::Mysql, "sys"));
    assert!(!is_system_database(Engine::Mysql, "loja"));
}

#[test]
fn names_from_the_folder() {
    assert_eq!(
        name_for("clinic-reports-system", 63),
        "clinic_reports_system"
    );
    assert_eq!(name_for("store_api", 32), "store_api");
    assert_eq!(name_for("3d-viewer", 32), "db_3d_viewer");
    assert_eq!(name_for("Globex--CaseStudies", 32), "globex_casestudies");
    let long = name_for("globex-casestudies-cms-and-more-words", 32);
    assert!(long.len() <= 32 && !long.ends_with('_'), "{long}");
    assert!(valid_name("store_api", Engine::Postgres));
    assert!(!valid_name("Store", Engine::Postgres));
    assert!(!valid_name("a;drop", Engine::Mysql));
    assert!(!valid_name(&"a".repeat(33), Engine::Mysql));
}

#[test]
fn env_keys_replace_in_place_and_add_the_missing() {
    let text = "APP_NAME=x\r\nDB_CONNECTION=sqlite\r\n# DB_HOST=127.0.0.1\r\nDB_DATABASE=old\r\nMAIL_HOST=m\r\n";
    let keys = vec![
        ("DB_CONNECTION".to_string(), "pgsql".to_string()),
        ("DB_HOST".into(), "127.0.0.1".into()),
        ("DB_PORT".into(), "5432".into()),
        ("DB_DATABASE".into(), "shop".into()),
        ("DB_PASSWORD".into(), "s3cret-Value".into()),
    ];
    let out = set_env_keys(text, &keys);
    assert_eq!(
        out,
        "APP_NAME=x\r\nDB_CONNECTION=pgsql\r\nDB_HOST=127.0.0.1\r\nDB_DATABASE=shop\r\nDB_PORT=5432\r\nDB_PASSWORD=s3cret-Value\r\nMAIL_HOST=m\r\n"
    );
    assert_eq!(env_value(&out, "DB_PORT").as_deref(), Some("5432"));
    assert_eq!(
        env_value("DB_PASSWORD=\"a b\"\n", "DB_PASSWORD").as_deref(),
        Some("a b")
    );
    let masked = mask_env(&out);
    assert!(!masked.contains("s3cret"), "{masked}");
    assert!(masked.contains("DB_PASSWORD=********"));
    assert!(set_env_keys("", &keys).ends_with("DB_PASSWORD=s3cret-Value\n"));
}

#[test]
fn the_env_is_written_with_a_backup_and_a_masked_diff() {
    let t = crate::testing::TestDir::new("dbtools-env");
    let l = t.layout();
    let p = t.path.join(r"www\shop");
    fs::create_dir_all(&p).unwrap();
    fs::write(
        p.join(".env"),
        "APP_KEY=base64:abc\nDB_CONNECTION=mysql\nDB_PASSWORD=old-pass\n",
    )
    .unwrap();
    let keys = vec![
        ("DB_CONNECTION".to_string(), "pgsql".to_string()),
        ("DB_PASSWORD".into(), "new-pass-123".into()),
    ];
    let plan = plan_env(&p, &keys).unwrap();
    assert!(plan.exists && !plan.is_noop());
    let shown = textdiff::to_text(&plan.hunks);
    assert!(
        !shown.contains("old-pass") && !shown.contains("new-pass"),
        "{shown}"
    );
    assert!(!shown.contains("base64:abc"));
    assert!(shown.contains("DB_CONNECTION=pgsql"));
    // A change after the plan is refused.
    fs::write(p.join(".env"), "changed\n").unwrap();
    assert!(apply_env(&l, &plan).is_err());
    fs::write(
        p.join(".env"),
        "APP_KEY=base64:abc\nDB_CONNECTION=mysql\nDB_PASSWORD=old-pass\n",
    )
    .unwrap();
    let b = apply_env(&l, &plan).unwrap().unwrap();
    assert!(b.starts_with(l.backup_dir()));
    assert!(fs::read_to_string(&b).unwrap().contains("old-pass"));
    let now = fs::read_to_string(p.join(".env")).unwrap();
    assert!(now.contains("DB_PASSWORD=new-pass-123") && now.contains("APP_KEY=base64:abc"));
    // Without a .env, from the .env.example.
    let q = t.path.join(r"www\blog");
    fs::create_dir_all(&q).unwrap();
    fs::write(
        q.join(".env.example"),
        "APP_NAME=Blog\nDB_CONNECTION=sqlite\n",
    )
    .unwrap();
    let plan = plan_env(&q, &keys).unwrap();
    assert!(!plan.exists);
    assert!(apply_env(&l, &plan).unwrap().is_none());
    assert!(
        fs::read_to_string(q.join(".env"))
            .unwrap()
            .starts_with("APP_NAME=Blog\n")
    );
}

#[test]
fn checks_skip_what_is_not_this_pc() {
    let t = crate::testing::TestDir::new("dbtools-check");
    let mk = |name: &str, env: Option<&str>| {
        let p = t.path.join(name);
        fs::create_dir_all(&p).unwrap();
        if let Some(e) = env {
            fs::write(p.join(".env"), e).unwrap();
        }
        (name.to_string(), p)
    };
    let projects = vec![
        mk("a", None),
        mk(
            "b",
            Some("DB_CONNECTION=pgsql\nDB_HOST=203.0.113.10\nDB_PASSWORD=x\n"),
        ),
        mk(
            "c",
            Some(
                "DB_CONNECTION=pgsql\nDB_HOST=127.0.0.1\nDB_PORT=5433\nDB_DATABASE=d\nDB_USERNAME=u\n",
            ),
        ),
        mk("d", Some("DB_CONNECTION=sqlite\n")),
    ];
    let servers = Servers {
        mysql: None,
        postgres: Some((t.path.join("bin"), 5432)),
    };
    let r = check_projects(&projects, &servers, &crate::testing::FakeTool);
    let got: Vec<&str> = r.iter().map(|c| c.result.as_str()).collect();
    assert_eq!(got, ["no-env", "remote", "other-port", "incomplete"]);
}
