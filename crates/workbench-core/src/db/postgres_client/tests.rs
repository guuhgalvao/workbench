use super::*;

#[test]
fn csv_of_psql() {
    let rows = parse_csv("a,1\r\n\"b,c\",\"say \"\"hi\"\"\"\n\"multi\nline\",\n");
    assert_eq!(
        rows,
        vec![
            vec!["a".to_string(), "1".into()],
            vec!["b,c".to_string(), "say \"hi\"".into()],
            vec!["multi\nline".to_string(), String::new()],
        ]
    );
    assert!(parse_csv("").is_empty());
    assert_eq!(parse_csv("x"), vec![vec!["x".to_string()]]);
}

#[test]
fn quoting() {
    assert_eq!(ident("my \"db\""), "\"my \"\"db\"\"\"");
    assert_eq!(literal("it's"), "'it''s'");
    assert_eq!(dump_name("a/b:c"), "a_b_c.dump");
}

fn inv() -> Inventory {
    Inventory {
        taken_at: "t".into(),
        host: "127.0.0.1".into(),
        port: 5432,
        server: BTreeMap::from([("server_version".into(), "17.11".into())]),
        roles: vec![RoleInv {
            name: "app".into(),
            attributes: vec!["login".into()],
            password: "scram".into(),
        }],
        databases: vec![DatabaseInv {
            name: "app".into(),
            owner: "app".into(),
            encoding: "UTF8".into(),
            provider: "c".into(),
            collate: "Portuguese_Brazil.1252".into(),
            ctype: "Portuguese_Brazil.1252".into(),
            bytes: 100,
            extensions: BTreeMap::from([("plpgsql".into(), "1.0".into())]),
            tables: vec![TableInv {
                name: "public.users".into(),
                rows: 3,
                hash: "123".into(),
            }],
            views: vec![],
            matviews: vec![],
            sequences: BTreeMap::from([("public.users_id_seq".into(), "3".into())]),
            functions: 1,
            triggers: 0,
        }],
    }
}

#[test]
fn the_same_data_with_a_new_version() {
    let b = inv();
    let mut a = inv();
    a.server.insert("server_version".into(), "18.7".into());
    a.databases[0].bytes = 200;
    a.roles.push(RoleInv {
        name: "postgres".into(),
        attributes: vec!["superuser".into()],
        password: "scram".into(),
    });
    let c = compare(&b, &a);
    assert!(c.differences.is_empty(), "{:?}", c.differences);
    assert!(c.notes.iter().any(|n| n.contains("17.11 -> 18.7")));
    assert_eq!((c.databases, c.tables, c.rows), (1, 1, 3));
}

#[test]
fn what_differs_is_named() {
    let b = inv();
    let mut a = inv();
    a.databases[0].tables[0].hash = "124".into();
    a.databases[0]
        .sequences
        .insert("public.users_id_seq".into(), "1".into());
    a.databases[0].extensions.clear();
    a.roles[0].password = String::new();
    a.databases[0].collate = "pt-BR".into();
    let c = compare(&b, &a);
    let all = c.differences.join("\n");
    assert!(
        all.contains("app.public.users: the content differs"),
        "{all}"
    );
    assert!(all.contains("sequence public.users_id_seq at 3 before, 1 after"));
    assert!(all.contains("extension plpgsql is missing"));
    assert!(all.contains("role app: a password before, no password after"));
    assert!(all.contains("collate Portuguese_Brazil.1252 before, pt-BR after"));
    let mut gone = inv();
    gone.databases.clear();
    assert_eq!(compare(&b, &gone).differences, ["database app is missing"]);
}

#[test]
fn what_every_migration_changes_is_a_note() {
    let c = Comparison {
        differences: vec![
            "role postgres: no password before, a password after".into(),
            "postgres: collate C before, pt-BR after".into(),
            "role app: a password before, no password after".into(),
            "shop: collate C before, pt-BR after".into(),
        ],
        notes: vec![],
        databases: 1,
        tables: 0,
        rows: 0,
    };
    let c = expected_on_restore(c, "postgres");
    assert_eq!(
        c.differences,
        [
            "role app: a password before, no password after",
            "shop: collate C before, pt-BR after"
        ]
    );
    assert_eq!(c.notes.len(), 2);
}

#[test]
fn the_expected_restore_error_is_left_out() {
    let err = "psql:globals.sql:14: ERROR:  role \"postgres\" already exists\n\
                   pg_restore: error: could not execute query: ERROR:  extension \"postgis\" is not available\n";
    assert_eq!(
        restore_errors(err, &["postgres".to_string()]),
        [
            "pg_restore: error: could not execute query: ERROR:  extension \"postgis\" is not available"
        ]
    );
    // A role of an earlier restore that stopped half-way is expected too.
    let err = "psql:<stdin>:6: ERROR:  role \"db\" already exists\n\
                   psql:<stdin>:8: ERROR:  role \"other\" already exists\n";
    assert_eq!(
        restore_errors(err, &["postgres".to_string(), "db".to_string()]),
        ["psql:<stdin>:8: ERROR:  role \"other\" already exists"]
    );
}

#[test]
fn the_superuser_keeps_its_password_on_restore() {
    let globals = "SET client_encoding = 'UTF8';\n\
            CREATE ROLE db;\n\
            ALTER ROLE db WITH SUPERUSER INHERIT LOGIN PASSWORD 'SCRAM-SHA-256$4096:a$b:c';\n\
            CREATE ROLE postgres;\n\
            ALTER ROLE postgres WITH SUPERUSER INHERIT CREATEROLE LOGIN PASSWORD 'SCRAM-SHA-256$4096:x$y:z';\n\
            ALTER ROLE \"Odd \"\"one\"\"\" WITH LOGIN PASSWORD 'it''s';\n\
            ALTER ROLE postgres SET search_path TO public;\n";
    let out = globals_for(globals, "postgres");
    assert!(out.contains(
        "ALTER ROLE db WITH SUPERUSER INHERIT LOGIN PASSWORD 'SCRAM-SHA-256$4096:a$b:c';"
    ));
    assert!(out.contains("ALTER ROLE postgres WITH SUPERUSER INHERIT CREATEROLE LOGIN;\n"));
    assert!(!out.contains("x$y:z"));
    assert!(out.contains("ALTER ROLE postgres SET search_path TO public;"));
    // A quoted name, and a password with a doubled quote.
    let out = globals_for(globals, "Odd \"one\"");
    assert!(out.contains("ALTER ROLE \"Odd \"\"one\"\"\" WITH LOGIN;\n"));
    assert!(out.contains("x$y:z"));
    // Another superuser name: nothing changes.
    assert_eq!(globals_for(globals, "admin"), globals);
}
