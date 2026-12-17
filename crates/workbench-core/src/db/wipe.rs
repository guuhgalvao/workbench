//! Dropping and emptying a database, with a backup before by default.

use super::*;

// ------------------------------------------------------------------ drop, empty

fn existing_database(admin: &Admin<'_>, db: &str) -> Result<()> {
    let engine = admin.engine();
    if is_system_database(engine, db) {
        return Err(err(
            engine,
            format!("{db} is a database of the server itself"),
        ));
    }
    if !list(admin)?.iter().any(|d| d.name == db) {
        return Err(err(engine, format!("the database {db} does not exist")));
    }
    Ok(())
}

/// A backup of one database, in the folder of the backups of its server
/// (`data\backup\<mysql|postgresql>\<ts>`), before it is dropped or emptied.
pub fn backup_one(
    admin: &Admin<'_>,
    layout: &Layout,
    db: &str,
    progress: &dyn Fn(&str),
) -> Result<PathBuf> {
    existing_database(admin, db)?;
    let dbs = [db.to_string()];
    Ok(match admin {
        Admin::Mysql(c) => mysql_client::backup(c, layout, &dbs, progress)?.dir,
        Admin::Postgres(c) => postgres_client::backup(c, layout, &dbs, progress)?.dir,
    })
}

/// Drops a database (PostgreSQL: closing its connections). Its users stay.
pub fn drop_database(admin: &Admin<'_>, db: &str) -> Result<()> {
    existing_database(admin, db)?;
    match admin {
        Admin::Mysql(c) => {
            c.execute_input(&format!("DROP DATABASE {};\n", mysql_client::ident(db)))
        }
        Admin::Postgres(c) => c.execute_input(
            "postgres",
            &format!(
                "DROP DATABASE {} WITH (FORCE);\n",
                postgres_client::ident(db)
            ),
        ),
    }
}

/// A charset or a collation name read from the server, put back in SQL.
fn plain_word(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The statements that empty a PostgreSQL database: every schema of its own
/// dropped (tables, views, sequences, functions, types…), `public` made
/// again as `initdb` makes it, and the extensions it had created again in
/// their schemas (`schemas`: its schemas; `extensions`: name and schema, in
/// the order they were created; `owner`: of the database).
pub fn pg_empty_sql(schemas: &[String], extensions: &[(String, String)], owner: &str) -> String {
    use postgres_client::ident;
    let mut sql = String::from("SET lock_timeout = '15s';\nBEGIN;\n");
    for s in schemas {
        sql.push_str(&format!("DROP SCHEMA {} CASCADE;\n", ident(s)));
    }
    sql.push_str(
        "CREATE SCHEMA public AUTHORIZATION pg_database_owner;\n\
         GRANT USAGE ON SCHEMA public TO PUBLIC;\n\
         COMMENT ON SCHEMA public IS 'standard public schema';\n",
    );
    let mut made = vec!["public".to_string()];
    for (name, schema) in extensions {
        if !made.contains(schema) && schemas.contains(schema) {
            sql.push_str(&format!(
                "CREATE SCHEMA {} AUTHORIZATION {};\n",
                ident(schema),
                ident(owner)
            ));
            made.push(schema.clone());
        }
        sql.push_str(&format!(
            "CREATE EXTENSION IF NOT EXISTS {} SCHEMA {} CASCADE;\n",
            ident(name),
            ident(schema)
        ));
    }
    sql.push_str("COMMIT;\n");
    sql
}

/// Empties a database, keeping it (its owner, users, privileges and
/// settings): MySQL drops and creates it again with the same charset and
/// collation (its privileges are kept by the server); PostgreSQL drops its
/// schemas in one transaction ([`pg_empty_sql`]).
pub fn empty_database(admin: &Admin<'_>, db: &str) -> Result<()> {
    existing_database(admin, db)?;
    let engine = admin.engine();
    match admin {
        Admin::Mysql(c) => {
            let rows = c.query(&format!(
                "SELECT DEFAULT_CHARACTER_SET_NAME, DEFAULT_COLLATION_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = '{}'",
                db.replace('\\', "\\\\").replace('\'', "''")
            ))?;
            let (cs, co) = match rows.first().map(|r| (r.first(), r.get(1))) {
                Some((Some(a), Some(b))) if plain_word(a) && plain_word(b) => {
                    (a.clone(), b.clone())
                }
                _ => return Err(err(engine, format!("the charset of {db} was not read"))),
            };
            let id = mysql_client::ident(db);
            c.execute_input(&format!(
                "DROP DATABASE {id};\nCREATE DATABASE {id} CHARACTER SET {cs} COLLATE {co};\n"
            ))
        }
        Admin::Postgres(c) => {
            let schemas: Vec<String> = c
                .query_in(
                    db,
                    "SELECT nspname FROM pg_namespace WHERE nspname NOT IN ('pg_catalog', 'information_schema') \
                     AND nspname NOT LIKE 'pg\\_toast%' AND nspname NOT LIKE 'pg\\_temp\\_%' ORDER BY 1",
                )?
                .into_iter()
                .filter_map(|r| r.into_iter().next())
                .collect();
            let extensions: Vec<(String, String)> = c
                .query_in(
                    db,
                    "SELECT e.extname, n.nspname FROM pg_extension e JOIN pg_namespace n ON n.oid = e.extnamespace \
                     WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') ORDER BY e.oid",
                )?
                .into_iter()
                .filter_map(|r| Some((r.first()?.clone(), r.get(1)?.clone())))
                .collect();
            let owner = pg_owner(c, db)?.unwrap_or_else(|| "postgres".into());
            c.execute_input(db, &pg_empty_sql(&schemas, &extensions, &owner))
        }
    }
}
