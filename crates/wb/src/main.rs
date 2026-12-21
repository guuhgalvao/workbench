//! `wb`: Workbench command line.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use workbench_core::Error;
use workbench_core::integration::IntegrateOptions;
use workbench_core::tools::Tool;

use cmd::OnOff;
use cmd::clean::CleanCommand;
use cmd::composer::ComposerCommand;
use cmd::db::DbCommand;
use cmd::dns::DnsCommand;
use cmd::git::GitCommand;
use cmd::mysql::MysqlCommand;
use cmd::new::NewCommand;
use cmd::node::NodeCommand;
use cmd::php::PhpCommand;
use cmd::postgres::PostgresCommand;
use cmd::project::ProjectCommand;
use cmd::python::PythonCommand;
use cmd::service::{MailpitCommand, ServiceCommand};
use cmd::shell::ShellCommand;
use cmd::site::SiteCommand;
use cmd::sqlite::SqliteCommand;
use cmd::system::PathCommand;
use cmd::tools::{PnpmCommand, ToolCommand};
use cmd::web::{HostsCommand, NginxCommand, SslCommand};
use ctx::{Ctx, tray_ctx};

mod cmd;
mod ctx;

#[derive(Parser)]
#[command(
    name = "wb",
    version,
    about = "Workbench: PHP versions and environment for C:\\workbench"
)]
struct Cli {
    #[command(flatten)]
    global: Global,
    #[command(subcommand)]
    command: Command,
}

/// Hidden flags used by the tests: a fake root and fake registry keys.
#[derive(Args)]
struct Global {
    /// Workbench root (default: C:\workbench).
    #[arg(long, global = true, hide = true)]
    root: Option<PathBuf>,
    /// Fake user environment key, under HKCU\Software\WorkbenchTest\.
    #[arg(long, global = true, hide = true)]
    user_env_key: Option<String>,
    /// Fake system environment key, under HKCU\Software\WorkbenchTest\.
    #[arg(long, global = true, hide = true)]
    system_env_key: Option<String>,
    /// Fake Run key (autostart), under HKCU\Software\WorkbenchTest\.
    #[arg(long, global = true, hide = true)]
    run_key: Option<String>,
    /// Local folder used instead of the network for downloads (tests).
    #[arg(long, global = true, hide = true, requires = "root")]
    catalog_dir: Option<PathBuf>,
    /// Folder used instead of the Recycle Bin (tests).
    #[arg(long, global = true, hide = true, requires = "root")]
    trash_dir: Option<PathBuf>,
    /// Folder used instead of the releases on GitHub (tests).
    #[arg(long, global = true, hide = true, requires = "root")]
    update_dir: Option<PathBuf>,
    /// Folder used as the user profile (the Git config, the ignore file and
    /// the SSH keys; tests). Without it a fake --root gets <root>\tmp\home.
    #[arg(long, global = true, hide = true, requires = "root")]
    home: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Set up this root from scratch (phase 23; simulated without --apply).
    Setup(cmd::setup::SetupArgs),
    /// Write the settings to a file (without passwords, keys or databases).
    Export(cmd::transfer::ExportArgs),
    /// Read a file of `wb export` (simulated without --apply).
    Import(cmd::transfer::ImportArgs),
    /// PHP versions.
    #[command(subcommand)]
    Php(PhpCommand),
    /// Check the environment (read-only).
    Doctor {
        /// Print the findings as JSON.
        #[arg(long)]
        json: bool,
    },
    /// What is in front of the Workbench or holds its ports (read-only).
    Conflicts {
        /// Print the findings as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Back up and restore the PATH.
    #[command(subcommand)]
    Path(PathCommand),
    /// Node versions (bin\node, npm with its cache in data\npm\cache).
    #[command(subcommand)]
    Node(NodeCommand),
    /// pnpm versions (bin\pnpm, PNPM_HOME in data\pnpm), apart from Node.
    #[command(subcommand)]
    Pnpm(PnpmCommand),
    /// Python versions (bin\python, a junction per line, PEP 514), the
    /// version a project asks for and its venvs.
    #[command(subcommand)]
    Python(PythonCommand),
    /// uv versions (bin\uv), held to the Pythons of Workbench.
    #[command(subcommand)]
    Uv(ToolCommand),
    /// Yarn versions (bin\yarn: the 1.x and the 2+, from the npm registry),
    /// the version each project asks for and the launchers that run it.
    #[command(subcommand)]
    Yarn(cmd::yarn::YarnCommand),
    /// Bun versions (bin/bun, BUN_INSTALL in data/bun).
    #[command(subcommand)]
    Bun(cmd::tools::RuntimeCommand),
    /// Deno versions (bin/deno, DENO_DIR and DENO_INSTALL_ROOT in data/deno).
    #[command(subcommand)]
    Deno(cmd::tools::RuntimeCommand),
    /// Java versions: the Temurin JDK (bin/java; JAVA_HOME and the PATH are set
    /// by wb integrate). The LTS lines are listed; --all adds 8, 11 and the
    /// newest non-LTS, and "install lts" takes the newest LTS.
    #[command(subcommand)]
    Java(cmd::java::JavaCommand),
    /// Composer versions (bin\composer), the fixed launchers, the migration
    /// of the loose composer.phar and what is in COMPOSER_HOME.
    #[command(subcommand)]
    Composer(ComposerCommand),
    /// Git (bin\git): the PortableGit of Git for Windows, one version at a
    /// time, updated by Workbench.
    #[command(subcommand)]
    Git(GitCommand),
    /// The services (MySQL, Mailpit), run by the Workbench tray.
    #[command(subcommand)]
    Service(ServiceCommand),
    /// MySQL: versions (bin\mysql), data (data\mysql\8.4), backups.
    #[command(subcommand)]
    Mysql(MysqlCommand),
    /// PostgreSQL: versions (bin\postgresql), the cluster
    /// (data\postgresql\<major>), the migration of another server, backups.
    #[command(subcommand)]
    Postgres(PostgresCommand),
    /// The databases of the MySQL and the PostgreSQL of Workbench: list,
    /// a database and a user for a project, import, export, the check of
    /// the .env of the projects.
    #[command(subcommand)]
    Db(DbCommand),
    /// SQLite, the command-line tools of sqlite.org: versions (bin\sqlite)
    /// and the backup of a database of a project.
    #[command(subcommand)]
    Sqlite(SqliteCommand),
    /// Mailpit, the local mailbox: versions (bin\mailpit) and the box.
    #[command(subcommand)]
    Mailpit(MailpitCommand),
    /// cloudflared, the client of the Cloudflare Quick Tunnel behind
    /// "wb share": versions (bin\cloudflared).
    #[command(subcommand)]
    Cloudflared(ToolCommand),
    /// The CLIs: the ones Workbench installs
    /// (bin\<id>, one version each) and the ones it only detects.
    #[command(subcommand)]
    Cli(cmd::cli::CliCommand),
    /// Nginx, the web server of the sites: versions (bin\nginx) and the
    /// generated configuration (etc\nginx).
    #[command(subcommand)]
    Nginx(NginxCommand),
    /// The sites (etc\sites.json): automatic from www, and manual.
    #[command(subcommand)]
    Site(SiteCommand),
    /// The PowerShell terminal hook: the versions of each folder.
    #[command(subcommand)]
    Shell(ShellCommand),
    /// The projects of www and apps: kind, site, Node, database, git.
    #[command(subcommand)]
    Project(ProjectCommand),
    /// A new project in www: Laravel (Composer), WordPress (the official
    /// zip) or blank, with its site, its database and its .env.
    #[command(subcommand)]
    New(NewCommand),
    /// Share a site on a public URL (Cloudflare Quick Tunnel), through the
    /// tray: `wb share <site>`, `wb share <site> --stop`, `wb share list`.
    Share {
        /// The site, or `list`.
        site: String,
        /// Stop sharing it.
        #[arg(long)]
        stop: bool,
        /// Only these e-mails (or `*@domain`) open it, with a PIN sent by
        /// e-mail (browsers only: webhooks do not pass). Repeatable.
        #[arg(long = "allowed-mail")]
        allowed_mail: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Local HTTPS: the CA of the Workbench and the certificates of the sites.
    #[command(subcommand)]
    Ssl(SslCommand),
    /// The names of the sites in the hosts file (written by an elevated script).
    #[command(subcommand)]
    Hosts(HostsCommand),
    /// The DNS of *.test and *.localhost (run by the tray) and the Windows
    /// rule (NRPT) that sends those names to it.
    #[command(subcommand)]
    Dns(DnsCommand),
    /// The Cleanup: what the projects and the Workbench keep that can be
    /// made again (dependencies, build outputs, caches, temporaries, old
    /// backups), and its removal; --apply removes.
    #[command(subcommand)]
    Clean(CleanCommand),
    /// Integrate this PC: add the Workbench entries to the user PATH, set
    /// COMPOSER_HOME and the pnpm variables, and create the missing
    /// junctions; --apply writes it.
    Integrate {
        /// Write the changes (with a backup first).
        #[arg(long)]
        apply: bool,
        /// PHP build for a missing junction (default: the newest).
        #[arg(long)]
        version: Option<String>,
        /// Node version for a missing bin\node\current (default: the newest).
        #[arg(long)]
        node_version: Option<String>,
        /// pnpm version for a missing bin\pnpm\current (default: the newest).
        #[arg(long)]
        pnpm_version: Option<String>,
        /// Python version for a missing bin\python\current (default: the newest).
        #[arg(long)]
        python_version: Option<String>,
        /// uv version for a missing bin\uv\current (default: the newest).
        #[arg(long)]
        uv_version: Option<String>,
        /// Composer version for a missing bin\composer\current (default: the newest).
        #[arg(long)]
        composer_version: Option<String>,
        /// Git version for a missing bin\git\current (default: the one installed).
        #[arg(long)]
        git_version: Option<String>,
        /// Yarn version for a missing bin\yarn\current (default: the newest).
        #[arg(long)]
        yarn_version: Option<String>,
        /// Bun version for a missing bin/bun/current (default: the newest).
        #[arg(long)]
        bun_version: Option<String>,
        /// Deno version for a missing bin/deno/current (default: the newest).
        #[arg(long)]
        deno_version: Option<String>,
        /// Java version for a missing bin\java\current (default: the newest).
        #[arg(long)]
        java_version: Option<String>,
        /// SQLite version for a missing bin\sqlite\current (default: the newest).
        #[arg(long)]
        sqlite_version: Option<String>,
        /// MySQL version for a missing bin\mysql\current (default: the newest).
        #[arg(long)]
        mysql_version: Option<String>,
        /// Mailpit version for a missing bin\mailpit\current (default: the newest).
        #[arg(long)]
        mailpit_version: Option<String>,
        /// Nginx version for a missing bin\nginx\current (default: the newest).
        #[arg(long)]
        nginx_version: Option<String>,
        /// PostgreSQL version for a missing bin\postgresql\current (default:
        /// the newest).
        #[arg(long)]
        postgres_version: Option<String>,
        /// Replace a COMPOSER_HOME that points somewhere else.
        #[arg(long)]
        replace_composer_home: bool,
        /// Replace a variable that points somewhere else (PNPM_HOME,
        /// pnpm_config_cache_dir, pnpm_config_state_dir, COMPOSER_HOME,
        /// NODE_EXTRA_CA_CERTS, JAVA_HOME).
        #[arg(long, value_name = "NAME")]
        replace: Vec<String>,
    },
    /// Disconnect this PC: remove the Workbench entries from the user PATH and
    /// our COMPOSER_HOME; --apply writes it. Never touches C:\workbench.
    Disconnect {
        /// Write the changes (with a backup first).
        #[arg(long)]
        apply: bool,
    },
    /// The folders of data and tmp (phase 16): move a root from before to
    /// the new layout.
    #[command(subcommand)]
    Layout(cmd::layout::LayoutCommand),
    /// Where this root is; repair a moved or copied one (phase 23).
    #[command(subcommand)]
    Root(cmd::root::RootCommand),
    /// The update of Workbench itself (phase 24): the version in use, a newer
    /// one on GitHub, and going back.
    #[command(subcommand, name = "self")]
    SelfUpdate(cmd::selfupdate::SelfCommand),
    /// What needs administrator (phase 23): a closed list, simulated first.
    #[command(subcommand)]
    Admin(cmd::admin::AdminCommand),
    /// Start Workbench.exe at login (HKCU Run key only). No argument shows
    /// the state; on/off simulate unless --apply is given.
    Autostart {
        #[arg(value_enum)]
        action: Option<OnOff>,
        /// Write the change.
        #[arg(long)]
        apply: bool,
        /// Change a Workbench value that starts another path.
        #[arg(long)]
        replace: bool,
    },
}

fn main() -> ExitCode {
    // The parser of all the commands needs more than the 1 MB of the main
    // thread of Windows in a debug build.
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(cli_main)
        .and_then(|t| t.join().map_err(|_| std::io::ErrorKind::Other.into()))
        .unwrap_or(ExitCode::FAILURE)
}

fn cli_main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode, Error> {
    let ctx = Ctx::new(&cli.global)?;
    let g = &cli.global;
    if !matches!(cli.command, Command::SelfUpdate(_)) {
        cmd::selfupdate::resume_cut(&ctx.layout);
    }
    match &cli.command {
        Command::SelfUpdate(c) => cmd::selfupdate::self_command(&ctx, g, c),
        Command::Php(c) => cmd::php::php_command(&ctx, g, c),
        Command::Doctor { json } => cmd::doctor::doctor(&ctx, *json),
        Command::Conflicts { json } => cmd::doctor::conflicts(&ctx, *json),
        Command::Path(c) => cmd::system::path_command(&ctx, c),
        Command::Node(c) => cmd::node::node_command(&ctx, c),
        Command::Pnpm(PnpmCommand::Common(c)) => cmd::tools::tool_command(&ctx, Tool::Pnpm, c),
        Command::Python(c) => cmd::python::python_command(&ctx, c),
        Command::Uv(c) => cmd::tools::tool_command(&ctx, Tool::Uv, c),
        Command::Yarn(c) => cmd::yarn::yarn_command(&ctx, c),
        Command::Bun(c) => cmd::tools::runtime_command(&ctx, Tool::Bun, c),
        Command::Deno(c) => cmd::tools::runtime_command(&ctx, Tool::Deno, c),
        Command::Java(c) => cmd::java::java_command(&ctx, c),
        Command::Composer(c) => cmd::composer::composer_command(&ctx, c),
        Command::Git(c) => cmd::git::git_command(&ctx, c),
        Command::Service(c) => cmd::service::service_command(&ctx, g, c),
        Command::Mysql(c) => cmd::mysql::mysql_command(&ctx, g, c),
        Command::Postgres(c) => cmd::postgres::postgres_command(&ctx, g, c),
        Command::Db(c) => cmd::db::db_command(&ctx, c),
        Command::Sqlite(SqliteCommand::Common(c)) => {
            cmd::tools::tool_command(&ctx, Tool::Sqlite, c)
        }
        Command::Sqlite(SqliteCommand::Backup { file, apply }) => {
            cmd::sqlite::backup(&ctx, file, *apply)
        }
        Command::Mailpit(c) => cmd::service::mailpit_command(&ctx, c),
        Command::Cloudflared(c) => cmd::tools::tool_command(&ctx, Tool::Cloudflared, c),
        Command::Cli(c) => cmd::cli::cli_command(&ctx, c),
        Command::Nginx(c) => cmd::web::nginx_command(&ctx, g, c),
        Command::Site(c) => cmd::site::site_command(&tray_ctx(&ctx, g), c),
        Command::New(c) => cmd::new::new_command(&ctx, g, c),
        Command::Project(c) => cmd::project::project_command(&ctx, g, c),
        Command::Shell(c) => cmd::shell::shell_command(&ctx, c),
        Command::Share {
            site,
            stop,
            allowed_mail,
            json,
        } => cmd::share::share(&tray_ctx(&ctx, g), site, *stop, allowed_mail, *json),
        Command::Hosts(c) => cmd::web::hosts_command(&ctx.layout, c),
        Command::Clean(c) => cmd::clean::clean_command(&ctx, c),
        Command::Dns(c) => cmd::dns::dns_command(&ctx.layout, c),
        Command::Ssl(c) => cmd::web::ssl_command(&ctx, g, c),
        Command::Integrate {
            apply,
            version,
            node_version,
            pnpm_version,
            python_version,
            uv_version,
            composer_version,
            git_version,
            yarn_version,
            bun_version,
            deno_version,
            java_version,
            sqlite_version,
            mysql_version,
            mailpit_version,
            nginx_version,
            postgres_version,
            replace_composer_home,
            replace,
        } => cmd::system::integrate(
            &ctx,
            *apply,
            &IntegrateOptions {
                version: version.clone(),
                replace_composer_home: *replace_composer_home
                    || replace
                        .iter()
                        .any(|r| r.eq_ignore_ascii_case("COMPOSER_HOME")),
                node_version: node_version.clone(),
                pnpm_version: pnpm_version.clone(),
                python_version: python_version.clone(),
                uv_version: uv_version.clone(),
                composer_version: composer_version.clone(),
                git_version: git_version.clone(),
                yarn_version: yarn_version.clone(),
                bun_version: bun_version.clone(),
                deno_version: deno_version.clone(),
                java_version: java_version.clone(),
                sqlite_version: sqlite_version.clone(),
                mysql_version: mysql_version.clone(),
                mailpit_version: mailpit_version.clone(),
                nginx_version: nginx_version.clone(),
                postgres_version: postgres_version.clone(),
                replace: replace.clone(),
            },
        ),
        Command::Disconnect { apply } => cmd::system::disconnect(&ctx, *apply),
        Command::Layout(c) => cmd::layout::layout_command(&ctx, g, c),
        Command::Admin(c) => cmd::admin::admin_command(&ctx, c),
        Command::Root(c) => cmd::root::root_command(&ctx, c),
        Command::Setup(a) => cmd::setup::setup_command(&ctx, g, a),
        Command::Export(a) => cmd::transfer::export_command(&ctx, a),
        Command::Import(a) => cmd::transfer::import_command(&ctx, a),
        Command::Autostart {
            action,
            apply,
            replace,
        } => cmd::system::autostart_cmd(&ctx, *action, *apply, *replace),
    }
}
