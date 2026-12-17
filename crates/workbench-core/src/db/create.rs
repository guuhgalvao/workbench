//! Creating a database (and its user, when it has its own), with the plan
//! first.

use super::*;

/// What [`apply_create`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePlan {
    pub engine: Engine,
    /// The project whose `.env` gets the keys (none: only the database).
    pub project: Option<PathBuf>,
    pub database: String,
    pub user: String,
    /// The user of Workbench ([`SHARED_USER`]), not one of this database.
    pub shared: bool,
    /// The user is created (with a generated password); otherwise the user
    /// of Workbench gets this database too.
    pub new_user: bool,
    pub port: u16,
    pub problems: Vec<String>,
}

impl CreatePlan {
    pub fn ready(&self) -> bool {
        self.problems.is_empty()
    }
}

pub(super) fn user_exists(admin: &Admin<'_>, user: &str) -> Result<bool> {
    Ok(match admin {
        Admin::Mysql(c) => !c
            .query(&format!(
                "SELECT 1 FROM mysql.user WHERE user = '{}' LIMIT 1",
                user.replace('\'', "''")
            ))?
            .is_empty(),
        Admin::Postgres(c) => !c
            .query(&format!(
                "SELECT 1 FROM pg_roles WHERE rolname = {}",
                postgres_client::literal(user)
            ))?
            .is_empty(),
    })
}

/// What a new database is for.
pub struct CreateRequest<'a> {
    /// The project (its folder): the default name, and the `.env`.
    pub project: Option<&'a Path>,
    /// The name; from the folder of the project when not given.
    pub database: Option<&'a str>,
    /// A user of this database (with `per_database`); its name by default.
    pub user: Option<&'a str>,
    /// A user for this database instead of the user of Workbench
    /// (`data\settings.json`, `databases.userPerDatabase`).
    pub per_database: bool,
}

/// Plans a database (new) and its user: the user of Workbench (created the
/// first time), or a new user of its own.
pub fn plan_create(
    admin: &Admin<'_>,
    layout: &Layout,
    req: &CreateRequest<'_>,
) -> Result<CreatePlan> {
    let engine = admin.engine();
    let mut problems = Vec::new();
    let database = match (req.database.filter(|s| !s.is_empty()), req.project) {
        (Some(d), _) => d.to_string(),
        (None, Some(p)) => name_for(
            &p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            engine.max_name(),
        ),
        (None, None) => {
            problems.push("the name of the database is needed (or a project)".into());
            String::new()
        }
    };
    let shared = !req.per_database;
    let user = if shared {
        SHARED_USER.to_string()
    } else {
        req.user
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| database.clone())
    };
    for (what, n) in [("database", &database), ("user", &user)] {
        if !n.is_empty() && !valid_name(n, engine) {
            problems.push(format!(
                "the {what} name {n:?} must use lowercase letters, digits and _, start with a letter and have at most {} characters",
                engine.max_name()
            ));
        }
    }
    let mut new_user = true;
    if problems.is_empty() {
        let existing: Vec<String> = list(admin)?.into_iter().map(|d| d.name).collect();
        if existing.contains(&database) || is_system_database(engine, &database) {
            problems.push(format!("the database {database} already exists"));
        }
        let exists = user_exists(admin, &user)?;
        if shared {
            new_user = !exists;
            if exists && !secret::is_remembered_for(layout, shared_secret(engine)) {
                problems.push(format!(
                    "the user {user} exists, but its password is not remembered on this PC: give it a new one first (wb db user {} --reset)",
                    match engine {
                        Engine::Mysql => "mysql",
                        Engine::Postgres => "postgres",
                    }
                ));
            }
        } else if exists {
            problems.push(format!(
                "the user {user} already exists (its password is never changed here)"
            ));
        }
    }
    Ok(CreatePlan {
        engine,
        project: req.project.map(Path::to_path_buf),
        database,
        user,
        shared,
        new_user,
        port: admin.port(),
        problems,
    })
}

/// The databases of the server itself, never created, emptied or dropped.
pub fn is_system_database(engine: Engine, name: &str) -> bool {
    match engine {
        Engine::Mysql => mysql_client::SYSTEM_SCHEMAS.contains(&name),
        Engine::Postgres => matches!(name, "postgres" | "template0" | "template1"),
    }
}

/// The keys of the `.env` of a Laravel project for `plan`.
pub fn env_keys(plan: &CreatePlan, password: &Password) -> Vec<(String, String)> {
    vec![
        ("DB_CONNECTION".into(), plan.engine.laravel().into()),
        ("DB_HOST".into(), "127.0.0.1".into()),
        ("DB_PORT".into(), plan.port.to_string()),
        ("DB_DATABASE".into(), plan.database.clone()),
        ("DB_USERNAME".into(), plan.user.clone()),
        ("DB_PASSWORD".into(), password.as_str().to_string()),
    ]
}

/// The statements of [`apply_create`] (`password`: of a new user only).
pub fn create_sql(plan: &CreatePlan, password: Option<&Password>) -> Result<String> {
    let mut sql = String::new();
    match plan.engine {
        Engine::Mysql => {
            let db = mysql_client::ident(&plan.database);
            sql.push_str(&format!(
                "CREATE DATABASE {db} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;\n"
            ));
            for host in MYSQL_HOSTS {
                if let Some(p) = password {
                    sql.push_str(&format!(
                        "CREATE USER '{}'@'{host}' IDENTIFIED BY {};\n",
                        plan.user,
                        mysql_password_literal(p)
                    ));
                }
                // The user of Workbench reaches every database; a user of
                // its own, only this one.
                if !plan.shared {
                    sql.push_str(&format!(
                        "GRANT ALL PRIVILEGES ON {db}.* TO '{}'@'{host}';\n",
                        plan.user
                    ));
                }
            }
            if plan.shared {
                sql.push_str(&all_databases_sql(Engine::Mysql));
            }
        }
        Engine::Postgres => {
            let user = postgres_client::ident(&plan.user);
            if let Some(p) = password {
                let v = scram::verifier(p.as_str())?;
                sql.push_str(&format!(
                    "CREATE ROLE {user} LOGIN PASSWORD {};\n",
                    postgres_client::literal(&v)
                ));
            }
            if plan.shared {
                sql.push_str(&all_databases_sql(Engine::Postgres));
            }
            // The owner of the database owns its schema public too
            // (pg_database_owner, 15+): everything the project creates.
            sql.push_str(&format!(
                "CREATE DATABASE {} OWNER {user} ENCODING 'UTF8';\n",
                postgres_client::ident(&plan.database)
            ));
        }
    }
    Ok(sql)
}

/// Creates the database, with its user as the owner of everything in it
/// (PostgreSQL) or with every privilege on it (MySQL). Returns the password
/// of the user: a generated one for a new user (the one of Workbench is
/// remembered before it is created), the remembered one otherwise.
pub fn apply_create(admin: &Admin<'_>, layout: &Layout, plan: &CreatePlan) -> Result<Password> {
    if !plan.ready() {
        return Err(err(plan.engine, plan.problems.join("; ")));
    }
    let secret = shared_secret(plan.engine);
    let password = if plan.new_user {
        let made = Password::new(scram::random_password(24)?);
        if plan.shared {
            secret::remember_for(layout, secret, &made)?;
        }
        made
    } else {
        secret::recall_for(layout, secret)?.ok_or_else(|| {
            err(
                plan.engine,
                format!("the password of {} is not remembered", plan.user),
            )
        })?
    };
    let sql = create_sql(plan, plan.new_user.then_some(&password))?;
    match admin {
        Admin::Mysql(c) => c.execute_input(&sql)?,
        Admin::Postgres(c) => c.execute_input("postgres", &sql)?,
    }
    Ok(password)
}
