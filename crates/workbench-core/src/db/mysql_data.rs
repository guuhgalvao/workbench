//! The data of the MySQL of Workbench (`data\mysql\8.4`) and its `my.ini`.
//!
//! - [`plan_migrate`] / [`apply_migrate`]: **copies** (never moves) the data
//!   folder of Laragon. Refused while a `mysqld.exe` runs or when the last
//!   stop there was not clean ([`mysql::shutdown_check`]), when the
//!   destination exists or the disk is too full. Every file is hashed
//!   (SHA-256) at the source and in the copy, in `tmp\staging`; only then
//!   a rename makes it `data\mysql\8.4`. The list goes to
//!   `data\backup\mysql\<ts>-migrate\files.json`. The source is only read.
//! - [`plan_init`] / [`apply_init`]: a new, empty data folder
//!   (`mysqld --initialize-insecure`, root without a password until the
//!   screen or `wb mysql password` sets one).
//! - [`plan_config`] / [`apply_config`]: `etc\mysql\my.ini` written again
//!   from [`mysql::my_ini`], with the diff first and a dated backup.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::install::download::{self, Tools};
use crate::install::staging;
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::platform::winapi;
use crate::platform::winproc;
use crate::tools::mysql::{self, SERIES, ShutdownCheck};
use crate::tools::{self, Tool, ToolInstall};
use crate::util::textdiff::{self, Hunk};

/// The default data folder of Laragon on this PC.
pub const LARAGON_DATA: &str = r"C:\laragon\data\mysql-8.4";

/// The MySQL the service runs (`bin\mysql\current`).
pub fn active_install(layout: &Layout) -> Result<ToolInstall> {
    let found = tools::discover(layout, Tool::Mysql)?;
    let a = tools::active(layout, &found)?;
    match a.install() {
        Some(i) => Ok(i.clone()),
        None => Err(Error::Service {
            name: "MySQL".into(),
            message: "no active version in bin\\mysql\\current (wb mysql install / wb mysql use)"
                .into(),
        }),
    }
}

fn dir_files(dir: &Path) -> Result<Vec<(PathBuf, u64)>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).map_err(|e| Error::io(&d, e))? {
            let e = e.map_err(|err| Error::io(&d, err))?;
            let p = e.path();
            let meta = fs::symlink_metadata(&p).map_err(|err| Error::io(&p, err))?;
            if meta.is_dir() {
                stack.push(p);
            } else if meta.is_file() {
                out.push((p, meta.len()));
            }
        }
    }
    out.sort();
    Ok(out)
}

// ------------------------------------------------------------------ migrate

/// What [`apply_migrate`] will do, and why it would refuse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigratePlan {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub files: usize,
    pub bytes: u64,
    pub free_bytes: u64,
    /// The last version that ran on the source.
    pub source_version: Option<String>,
    /// The MySQL that will run the copy (it updates the data on its first
    /// start when newer).
    pub target_version: Option<String>,
    pub shutdown: ShutdownCheck,
    /// The `mysqld.exe` running on the source now (PID and path).
    pub running: Vec<String>,
    /// Why it is refused; empty when it can go.
    pub problems: Vec<String>,
}

impl MigratePlan {
    pub fn ready(&self) -> bool {
        self.problems.is_empty()
    }
}

/// The `mysqld.exe` running on the data folder `dir`: a server writes its
/// PID to `<host>.pid` there (other MySQL servers of the PC do not count).
fn running_mysqld(dir: &Path) -> Vec<String> {
    let pids: Vec<u32> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .ends_with(".pid")
                })
                .filter_map(|e| fs::read_to_string(e.path()).ok()?.trim().parse().ok())
                .collect()
        })
        .unwrap_or_default();
    winproc::processes_named("mysqld.exe")
        .unwrap_or_default()
        .into_iter()
        .filter(|(pid, _)| pids.contains(pid))
        .map(|(pid, path)| match path {
            Some(p) => format!("PID {pid}, {}", p.display()),
            None => format!("PID {pid}"),
        })
        .collect()
}

/// Plans the copy of `source` (the data folder of Laragon) to `data\mysql\8.4`.
pub fn plan_migrate(layout: &Layout, source: &Path) -> Result<MigratePlan> {
    let dest = layout.mysql_data_dir(SERIES);
    let mut problems = Vec::new();
    let has_data = source.join("mysql.ibd").is_file();
    if !has_data {
        problems.push(format!(
            "{} is not a MySQL data folder (no mysql.ibd)",
            source.display()
        ));
    }
    let files = if has_data {
        dir_files(source)?
    } else {
        Vec::new()
    };
    let bytes: u64 = files.iter().map(|f| f.1).sum();
    let shutdown = mysql::shutdown_check(source, None);
    if has_data && !shutdown.clean {
        let mut why = Vec::new();
        if !shutdown.pid_files.is_empty() {
            why.push(format!("{} is still there", shutdown.pid_files.join(", ")));
        }
        if shutdown.log_says_running {
            why.push("the log ends without \"Shutdown complete\"".to_string());
        }
        problems.push(format!(
            "the last stop of that MySQL was not clean ({}): start it once in Laragon and stop it cleanly",
            why.join("; ")
        ));
    }
    let running = running_mysqld(source);
    if !running.is_empty() {
        problems.push(format!(
            "the MySQL of that folder is running ({}): stop it first",
            running.join("; ")
        ));
    }
    if dest.exists() {
        problems.push(format!(
            "{} already exists (it is never overwritten)",
            dest.display()
        ));
    }
    let free_bytes = winapi::free_bytes(&layout.root).unwrap_or(0);
    // The copy, and as much again for what the first start writes.
    if free_bytes < bytes.saturating_mul(2) {
        problems.push(format!(
            "not enough free space ({} MB free, {} MB needed)",
            free_bytes / 1_048_576,
            bytes.saturating_mul(2) / 1_048_576
        ));
    }
    let target = active_install(layout).ok();
    let source_version = mysql::data_version(source);
    if target.is_none() {
        problems.push("no MySQL in bin\\mysql\\current yet (wb mysql install)".into());
    }
    if let (Some(t), Some(s)) = (&target, &source_version)
        && t.version < *s
    {
        problems.push(format!(
            "the data is from MySQL {s}, newer than {} in bin\\mysql\\current",
            t.version
        ));
    }
    Ok(MigratePlan {
        source: source.to_path_buf(),
        dest,
        files: files.len(),
        bytes,
        free_bytes,
        source_version: source_version.map(|v| v.to_string()),
        target_version: target.map(|t| t.version.to_string()),
        shutdown,
        running,
        problems,
    })
}

/// One file of the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopiedFile {
    /// Relative to the data folder.
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Result of [`apply_migrate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateOutcome {
    pub dest: PathBuf,
    pub files: usize,
    pub bytes: u64,
    /// `data\backup\mysql\<ts>-migrate\files.json`.
    pub record: PathBuf,
}

/// Copies the data folder of `plan` (see the module docs). `progress` gets
/// the bytes copied so far and the total.
pub fn apply_migrate(
    layout: &Layout,
    plan: &MigratePlan,
    tools: &Tools<'_>,
    progress: &dyn Fn(u64, u64),
) -> Result<MigrateOutcome> {
    let fresh = plan_migrate(layout, &plan.source)?;
    if !fresh.ready() {
        return Err(Error::Migration {
            what: "the MySQL data".into(),
            message: fresh.problems.join("; "),
        });
    }
    let slot = staging::reserve(layout, "mysql-data-8.4", &plan.dest)?;
    slot.build(tools, |staging| {
        let files = dir_files(&plan.source)?;
        let total: u64 = files.iter().map(|f| f.1).sum();
        let mut done = 0u64;
        let mut record = Vec::new();
        for (src, len) in &files {
            if tools.progress.cancelled() {
                return Err(Error::Cancelled);
            }
            let rel = src
                .strip_prefix(&plan.source)
                .expect("inside the source")
                .to_path_buf();
            let to = staging.join(&rel);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
            }
            let before = download::sha256_file(src)?;
            fs::copy(src, &to).map_err(|e| Error::io(&to, e))?;
            let after = download::sha256_file(&to)?;
            if before != after {
                return Err(Error::Migration {
                    what: rel.display().to_string(),
                    message: format!("the copy differs from the source ({before} / {after})"),
                });
            }
            done += len;
            progress(done, total);
            record.push(CopiedFile {
                path: rel.to_string_lossy().replace('\\', "/"),
                bytes: *len,
                sha256: after,
            });
        }
        // Empty folders (#innodb_temp may be empty) are kept.
        copy_empty_dirs(&plan.source, staging)?;
        // The source must still be stopped: nothing changed while copying.
        let again = mysql::shutdown_check(&plan.source, None);
        if !again.clean || !running_mysqld(&plan.source).is_empty() {
            return Err(Error::Migration {
                what: plan.source.display().to_string(),
                message: "a MySQL started while copying: the copy is discarded".into(),
            });
        }
        let dir = crate::db::mysql_client::new_dir(layout, "migrate")?;
        let path = dir.join("files.json");
        let json = serde_json::to_string_pretty(&serde_json::json!({
            "source": plan.source,
            "dest": plan.dest,
            "copiedAt": winapi::local_iso(),
            "files": record,
        }))
        .map_err(|e| Error::Json {
            path: path.clone(),
            source: e,
        })?;
        download::write_replace(&path, json.as_bytes())?;
        slot.commit()?;
        Ok(MigrateOutcome {
            dest: plan.dest.clone(),
            files: files.len(),
            bytes: total,
            record: path,
        })
    })
}

fn copy_empty_dirs(from: &Path, to: &Path) -> Result<()> {
    for e in fs::read_dir(from)
        .map_err(|e| Error::io(from, e))?
        .flatten()
    {
        let p = e.path();
        if p.is_dir() {
            let t = to.join(e.file_name());
            fs::create_dir_all(&t).map_err(|err| Error::io(&t, err))?;
            copy_empty_dirs(&p, &t)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ init

/// What [`apply_init`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitPlan {
    pub dest: PathBuf,
    pub version: String,
    pub exe: PathBuf,
    pub problems: Vec<String>,
}

pub fn plan_init(layout: &Layout) -> Result<InitPlan> {
    let dest = layout.mysql_data_dir(SERIES);
    let mut problems = Vec::new();
    if dest.exists() {
        problems.push(format!(
            "{} already exists (it is never overwritten)",
            dest.display()
        ));
    }
    let (version, exe) = match active_install(layout) {
        Ok(i) => (i.version.to_string(), i.exe()),
        Err(e) => {
            problems.push(e.to_string());
            (String::new(), PathBuf::new())
        }
    };
    Ok(InitPlan {
        dest,
        version,
        exe,
        problems,
    })
}

/// Creates an empty data folder with `mysqld --initialize-insecure`, in
/// `tmp\staging`, then renames it into place.
pub fn apply_init(
    layout: &Layout,
    plan: &InitPlan,
    tools: &Tools<'_>,
    runner: &dyn Runner,
) -> Result<PathBuf> {
    if !plan.problems.is_empty() {
        return Err(Error::Migration {
            what: "the MySQL data".into(),
            message: plan.problems.join("; "),
        });
    }
    ensure_config(layout, None)?;
    // The tmpdir of my.ini: mysqld refuses the data folder without it.
    let tmp = layout.mysql_tmp();
    fs::create_dir_all(&tmp).map_err(|e| Error::io(&tmp, e))?;
    let slot = staging::reserve(layout, "mysql-data-8.4", &plan.dest)?;
    slot.build(tools, |staging| {
        // mysqld wants a missing or empty folder.
        fs::remove_dir(staging).map_err(|e| Error::io(staging, e))?;
        let args = vec![
            format!("--defaults-file={}", layout.mysql_ini().display()),
            "--initialize-insecure".into(),
            format!("--datadir={}", staging.display()),
            "--console".into(),
        ];
        let out = runner.run(&plan.exe, &args, &[])?;
        if out.code != 0 || !staging.join("mysql.ibd").is_file() {
            // The first error says why; the last one is only "Aborting".
            let last = out
                .stderr
                .lines()
                .chain(out.stdout.lines())
                .find(|l| l.contains("[ERROR]") && !l.contains("[MY-010119]"))
                .unwrap_or("see the output of mysqld");
            return Err(Error::Service {
                name: "MySQL".into(),
                message: format!("--initialize-insecure failed: {last}"),
            });
        }
        slot.commit()?;
        Ok(plan.dest.clone())
    })
}

// ------------------------------------------------------------------ my.ini

/// What [`apply_config`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigPlan {
    pub path: PathBuf,
    pub exists: bool,
    pub port: u16,
    pub text: String,
    pub hunks: Vec<Hunk>,
}

impl ConfigPlan {
    pub fn is_noop(&self) -> bool {
        self.exists && self.hunks.is_empty()
    }
}

/// The port in `[mysqld]` of a `my.ini` text.
pub fn ini_port(text: &str) -> Option<u16> {
    let mut in_server = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_server = l.eq_ignore_ascii_case("[mysqld]");
            continue;
        }
        if in_server
            && let Some((k, v)) = l.split_once('=')
            && k.trim().eq_ignore_ascii_case("port")
        {
            return v.trim().parse().ok();
        }
    }
    None
}

/// Plans `etc\mysql\my.ini` for `port` (the settings' port when `None`).
pub fn plan_config(layout: &Layout, port: Option<u16>) -> Result<ConfigPlan> {
    let port = match port {
        Some(p) => p,
        None => crate::appsettings::load(layout)?.services.mysql.port,
    };
    let path = layout.mysql_ini();
    let current = fs::read_to_string(&path).ok();
    let text = mysql::my_ini(layout, port);
    let hunks = current
        .as_deref()
        .map(|c| textdiff::hunks(c, &text, 2))
        .unwrap_or_default();
    Ok(ConfigPlan {
        exists: current.is_some(),
        path,
        port,
        text,
        hunks,
    })
}

/// Writes the `my.ini` of `plan`, keeping the old one in
/// `data\backup\<ts>-mysql-config\`. Returns the backup folder.
pub fn apply_config(layout: &Layout, plan: &ConfigPlan) -> Result<Option<PathBuf>> {
    let backup = if plan.path.exists() {
        let (dir, _) = crate::platform::backup::new_backup_dir(layout, "mysql-config")?;
        let to = dir.join("my.ini");
        fs::copy(&plan.path, &to).map_err(|e| Error::io(&to, e))?;
        Some(dir)
    } else {
        None
    };
    download::write_replace(&plan.path, plan.text.as_bytes())?;
    Ok(backup)
}

/// Creates `etc\mysql\my.ini` when it is missing (no diff: nothing to
/// lose). Returns true when it was created.
pub fn ensure_config(layout: &Layout, port: Option<u16>) -> Result<bool> {
    if layout.mysql_ini().exists() {
        return Ok(false);
    }
    let plan = plan_config(layout, port)?;
    apply_config(layout, &plan)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
    use crate::testing::{TestDir, fake_mysql_install};

    /// The files of a copy that differ from its `files.json` (the SHA-256
    /// of each file).
    fn verify_copy(dest: &Path, record: &Path) -> Vec<String> {
        #[derive(serde::Deserialize)]
        struct Rec {
            files: Vec<CopiedFile>,
        }
        let r: Rec = serde_json::from_str(&fs::read_to_string(record).unwrap()).unwrap();
        let mut bad = Vec::new();
        for f in r.files {
            let p = dest.join(f.path.replace('/', "\\"));
            match download::sha256_file(&p) {
                Ok(s) if s == f.sha256 => {}
                Ok(_) => bad.push(format!("{}: other content", f.path)),
                Err(_) => bad.push(format!("{}: missing", f.path)),
            }
        }
        bad
    }

    fn fake_data(dir: &Path, clean: bool) {
        fs::create_dir_all(dir.join(r"#innodb_temp")).unwrap();
        fs::create_dir_all(dir.join("api@002dx")).unwrap();
        fs::write(dir.join("mysql.ibd"), vec![1u8; 5000]).unwrap();
        fs::write(dir.join(r"api@002dx\t1.ibd"), vec![2u8; 3000]).unwrap();
        fs::write(
            dir.join("mysql_upgrade_history"),
            r#"{"file_format":"1","upgrade_history":[{"date":"x","version":"8.4.3"}]}"#,
        )
        .unwrap();
        let log = if clean {
            "ready for connections\nShutdown complete (mysqld 8.4.3)\n"
        } else {
            "ready for connections\n"
        };
        fs::write(dir.join("mysqld.log"), log).unwrap();
        if !clean {
            fs::write(dir.join("PC.pid"), "1").unwrap();
        }
    }

    fn tools<'a>(f: &'a DirFetcher, t: &'a FolderTrash) -> Tools<'a> {
        Tools {
            fetcher: f,
            trash: t,
            progress: &NoProgress,
        }
    }

    #[test]
    fn the_copy_is_refused_when_unclean_and_checked_file_by_file() {
        let t = TestDir::new("mysql-migrate");
        let l = t.layout();
        let src = t.path.join(r"laragon\data\mysql-8.4");
        fake_data(&src, false);
        let fetcher = DirFetcher {
            dir: t.path.join("none"),
        };
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };

        let plan = plan_migrate(&l, &src).unwrap();
        assert!(!plan.ready());
        let all = plan.problems.join("\n");
        assert!(all.contains("not clean (PC.pid is still there"), "{all}");
        assert!(all.contains("no MySQL in bin\\mysql\\current"), "{all}");
        assert!(apply_migrate(&l, &plan, &tools(&fetcher, &trash), &|_, _| {}).is_err());
        assert!(!l.mysql_data_dir(SERIES).exists());

        // Stopped cleanly, with MySQL installed: copied.
        fs::remove_file(src.join("PC.pid")).unwrap();
        fs::write(
            src.join("mysqld.log"),
            "ready for connections\nShutdown complete (mysqld 8.4.3)\n",
        )
        .unwrap();
        let dir = fake_mysql_install(&l, "8.4.13.1");
        crate::install::current::switch(&l.mysql_current_link(), &dir).unwrap();
        let plan = plan_migrate(&l, &src).unwrap();
        assert!(plan.ready(), "{:?}", plan.problems);
        assert_eq!(plan.files, 4);
        assert_eq!(plan.source_version.as_deref(), Some("8.4.3"));
        assert_eq!(plan.target_version.as_deref(), Some("8.4.13.1"));
        let seen = std::sync::Mutex::new(Vec::new());
        let out = apply_migrate(&l, &plan, &tools(&fetcher, &trash), &|d, t| {
            seen.lock().unwrap().push((d, t));
        })
        .unwrap();
        assert_eq!(out.files, 4);
        assert_eq!(
            seen.lock().unwrap().last().copied(),
            Some((plan.bytes, plan.bytes))
        );
        let dest = l.mysql_data_dir(SERIES);
        assert!(dest.join(r"api@002dx\t1.ibd").is_file());
        assert!(dest.join("#innodb_temp").is_dir(), "empty folders kept");
        assert!(src.join("mysql.ibd").is_file(), "the source stays");
        assert!(verify_copy(&dest, &out.record).is_empty());
        fs::write(dest.join("mysql.ibd"), b"changed").unwrap();
        assert_eq!(
            verify_copy(&dest, &out.record),
            ["mysql.ibd: other content"]
        );
        // Never over an existing data folder.
        let again = plan_migrate(&l, &src).unwrap();
        assert!(again.problems.iter().any(|p| p.contains("already exists")));
    }

    #[test]
    fn my_ini_is_created_then_changed_with_a_diff_and_a_backup() {
        let t = TestDir::new("mysql-config");
        let l = t.layout();
        assert!(ensure_config(&l, Some(47306)).unwrap());
        let text = fs::read_to_string(l.mysql_ini()).unwrap();
        assert_eq!(ini_port(&text), Some(47306));
        assert!(!ensure_config(&l, Some(3306)).unwrap(), "kept");
        let plan = plan_config(&l, Some(3306)).unwrap();
        assert!(!plan.is_noop());
        let diff = textdiff::to_text(&plan.hunks);
        assert!(
            diff.contains("-port=47306") && diff.contains("+port=3306"),
            "{diff}"
        );
        let backup = apply_config(&l, &plan).unwrap().unwrap();
        assert_eq!(fs::read_to_string(backup.join("my.ini")).unwrap(), text);
        assert!(plan_config(&l, Some(3306)).unwrap().is_noop());
        assert_eq!(ini_port("[client]\nport=1\n[mysqld]\nport = 2\n"), Some(2));
    }
}
