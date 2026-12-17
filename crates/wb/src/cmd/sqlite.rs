//! `wb db … sqlite` and `wb sqlite backup`: the SQLite files of the projects
//! (phase 21). The versions of the CLI are `cmd::tools`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::db;
use workbench_core::db::sqlite::{self, RealShell, SqliteFile};
use workbench_core::install::download::{FolderTrash, RecycleBin, Trash};
use workbench_core::layout::Layout;
use workbench_core::{Error, Result};

use super::tools::ToolCommand;
use crate::ctx::{Ctx, print_json, simulation};

#[derive(Subcommand)]
pub enum SqliteCommand {
    /// A copy of a SQLite database of a project in data\backup\sqlite.
    Backup {
        /// A path, <project> or <project>:<path below it>.
        file: String,
        #[arg(long)]
        apply: bool,
    },
    #[command(flatten)]
    Common(ToolCommand),
}

fn cwd() -> Result<PathBuf> {
    std::env::current_dir().map_err(|e| Error::Io {
        path: PathBuf::from("."),
        source: e,
    })
}

fn trash(ctx: &Ctx) -> Box<dyn Trash> {
    match &ctx.trash_dir {
        Some(d) => Box::new(FolderTrash { dir: d.clone() }),
        None => Box::new(RecycleBin),
    }
}

fn find(layout: &Layout, spec: &str) -> Result<SqliteFile> {
    sqlite::find(layout, spec, &cwd()?)
}

fn mb(b: u64) -> String {
    if b < 1_048_576 {
        format!("{} KB", b.div_ceil(1024))
    } else {
        format!("{:.1} MB", b as f64 / 1_048_576.0)
    }
}

fn describe(f: &SqliteFile) -> String {
    format!("{}: {}", f.project, f.path.display())
}

/// `wb db list --engine sqlite`.
pub fn list(layout: &Layout, json: bool) -> Result<ExitCode> {
    let files = sqlite::list(layout)?;
    if json {
        print_json(&serde_json::json!({ "files": files }));
        return Ok(ExitCode::SUCCESS);
    }
    if files.is_empty() {
        println!("No SQLite database in the projects.");
        return Ok(ExitCode::SUCCESS);
    }
    println!("SQLite databases of the projects:");
    for f in &files {
        let mut notes = Vec::new();
        if f.from_env {
            notes.push(".env");
        }
        if f.relative_env {
            notes.push("relative in .env");
        }
        if f.empty {
            notes.push("empty");
        }
        if f.outside {
            notes.push("outside the project: backup and export only");
        }
        if f.in_use {
            notes.push("in use");
        }
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!("  [{}]", notes.join(", "))
        };
        println!(
            "  {:<16} {:<40} {:>9}{notes}",
            f.project,
            f.relative,
            mb(f.size + f.wal_size)
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub fn backup(ctx: &Ctx, spec: &str, apply: bool) -> Result<ExitCode> {
    let f = find(&ctx.layout, spec)?;
    println!("Back up {}", describe(&f));
    println!(
        "  into {}",
        ctx.layout.backup_dir().join("sqlite").display()
    );
    if !apply {
        simulation("back it up");
        return Ok(ExitCode::SUCCESS);
    }
    let shell = RealShell::new(&ctx.layout)?;
    let b = sqlite::backup(&ctx.layout, &shell, &f)?;
    println!("Backup: {} ({})", b.file.display(), mb(b.size));
    Ok(ExitCode::SUCCESS)
}

pub fn export(ctx: &Ctx, spec: &str, out: Option<&Path>) -> Result<ExitCode> {
    let f = find(&ctx.layout, spec)?;
    let out = match out {
        Some(o) => o.to_path_buf(),
        None => {
            let stem = f
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            db::export_name(&cwd()?, &format!("{}-{stem}", f.project))
        }
    };
    let shell = RealShell::new(&ctx.layout)?;
    let size = sqlite::export(&shell, &f, &out)?;
    println!(
        "Exported {} to {} ({})",
        describe(&f),
        out.display(),
        mb(size)
    );
    Ok(ExitCode::SUCCESS)
}

fn backup_line(backup: bool) {
    println!(
        "  {}",
        if backup {
            r"a backup first, in data\backup\sqlite"
        } else {
            "no backup (--no-backup)"
        }
    );
}

/// Refuses in the simulation too what `--apply` would refuse.
fn only_read(f: &SqliteFile) -> Result<()> {
    if f.outside {
        return Err(Error::Sqlite {
            name: f.path.display().to_string(),
            message: "outside the folder of its project: only backup and export".into(),
        });
    }
    Ok(())
}

fn finished(done: &sqlite::Changed, what: &str) {
    if let Some(b) = &done.backup {
        println!("Backup: {}", b.display());
    }
    println!("{what}");
    if let Some(left) = &done.left {
        println!(
            "The old files did not go to the Recycle Bin; they are in {}",
            left.display()
        );
    }
}

pub fn import(ctx: &Ctx, spec: &str, sql: &Path, backup: bool, apply: bool) -> Result<ExitCode> {
    let layout = &ctx.layout;
    let f = sqlite::find_or_new(layout, spec, &cwd()?)?;
    only_read(&f)?;
    println!("Import {} into {}", sql.display(), describe(&f));
    if f.missing {
        println!("  the database is created");
    } else {
        println!("  into a copy, which takes its place; the old file goes to the Recycle Bin");
        backup_line(backup);
    }
    sqlite::check_script(sql)?;
    if !apply {
        simulation("import it");
        return Ok(ExitCode::SUCCESS);
    }
    let shell = RealShell::new(layout)?;
    let done = sqlite::import(layout, &shell, &f, sql, backup, &*trash(ctx))?;
    finished(&done, "Imported.");
    Ok(ExitCode::SUCCESS)
}

pub fn drop_or_empty(
    ctx: &Ctx,
    spec: &str,
    empty: bool,
    backup: bool,
    apply: bool,
) -> Result<ExitCode> {
    let layout = &ctx.layout;
    let f = find(layout, spec)?;
    only_read(&f)?;
    if empty {
        println!(
            "Empty {}: an empty database with the same settings takes its place",
            describe(&f)
        );
    } else {
        println!("Delete {}", describe(&f));
    }
    let with = if f.companions.is_empty() {
        String::new()
    } else {
        format!(" with its {}", f.companions.join(", "))
    };
    println!("  the file goes to the Recycle Bin{with}");
    backup_line(backup);
    if !apply {
        simulation(if empty { "empty it" } else { "delete it" });
        return Ok(ExitCode::SUCCESS);
    }
    let trash = trash(ctx);
    let done = if empty {
        let shell = RealShell::new(layout)?;
        sqlite::empty(layout, &shell, &f, backup, &*trash)?
    } else {
        let shell = backup.then(|| RealShell::new(layout)).transpose()?;
        sqlite::delete(
            layout,
            shell.as_ref().map(|s| s as &dyn sqlite::Shell),
            &f,
            &*trash,
        )?
    };
    finished(&done, if empty { "Emptied." } else { "Deleted." });
    Ok(ExitCode::SUCCESS)
}
