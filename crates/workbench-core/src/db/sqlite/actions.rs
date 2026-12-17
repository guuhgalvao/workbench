//! Backup, export, import, empty and delete. See the module above for what
//! each one may touch.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Serialize;

use super::files::{COMPANIONS, companion, inside};
use super::{Call, Content, Header, Shell, SqliteFile, check_script, content, safe_error};
use crate::error::{Error, Result};
use crate::install::download::{Trash, recycle_bin_refuses, sha256_file};
use crate::layout::Layout;
use crate::platform::winapi;

fn fail(file: &Path, message: impl Into<String>) -> Error {
    Error::Sqlite {
        name: file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| file.display().to_string()),
        message: message.into(),
    }
}

fn run(shell: &dyn Shell, call: Call<'_>) -> Result<String> {
    let db = call.db.to_path_buf();
    let reply = shell.run(call)?;
    if reply.ok {
        Ok(reply.stdout)
    } else {
        Err(fail(&db, safe_error(&reply.stderr)))
    }
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "''"))
}

/// `VACUUM INTO` from the file opened read-only: its bytes and its `-wal`
/// stay as they are, and it may be in use.
fn copy_into(shell: &dyn Shell, from: &Path, to: &Path) -> Result<()> {
    let sql = format!("VACUUM INTO {};", quoted(to));
    run(
        shell,
        Call {
            db: from,
            flags: &["-readonly", "-cmd", ".timeout 5000"],
            command: Some(&sql),
            stdin: None,
            stdout: None,
        },
    )
    .map(|_| ())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub file: PathBuf,
    pub size: u64,
    pub sha256: String,
}

/// `data\backup\sqlite\<ts>-<project>~<path>`: the name tells the files
/// apart in the retention of the backups.
fn backup_dir(layout: &Layout, f: &SqliteFile) -> PathBuf {
    let place = if f.outside {
        f.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        f.relative.clone()
    };
    let label = backup_label(&f.project, &place);
    let root = layout.backup_dir().join("sqlite");
    let ts = winapi::local_timestamp();
    let mut dir = root.join(format!("{ts}-{label}"));
    let mut n = 2;
    while dir.exists() {
        dir = root.join(format!("{ts}-{label}-{n}"));
        n += 1;
    }
    dir
}

/// `<project>~<path>`, the name of the backups of one file.
pub(crate) fn backup_label(project: &str, place: &str) -> String {
    let mut label: String = format!("{project}~{place}")
        .chars()
        .map(|c| match c {
            '\\' | '/' => '+',
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c => c,
        })
        .collect();
    if label.chars().count() > 100 {
        label = label.chars().take(100).collect::<String>() + "~long";
    }
    // The retention drops a final `-<digits>` (a second backup in a second).
    if label
        .rsplit_once('-')
        .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        label.push('~');
    }
    label
}

/// A consistent copy in `data\backup\sqlite`, with an `info.json`.
pub fn backup(layout: &Layout, shell: &dyn Shell, f: &SqliteFile) -> Result<Backup> {
    if f.missing {
        return Err(fail(&f.path, "there is no file to back up"));
    }
    let dir = backup_dir(layout, f);
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let name = f.path.file_name().unwrap_or_default();
    let dest = dir.join(name);
    let made = copy_into(shell, &f.path, &dest).and_then(|()| {
        match content(&dest).map_err(|e| Error::io(&dest, e))? {
            Content::Other => Err(fail(&f.path, "the backup is not a database")),
            _ => Ok(()),
        }
    });
    if let Err(e) = made {
        // Only what this call made.
        let _ = fs::remove_file(&dest);
        let _ = fs::remove_dir(&dir);
        return Err(e);
    }
    let size = fs::metadata(&dest).map_err(|e| Error::io(&dest, e))?.len();
    let sha256 = sha256_file(&dest)?;
    let info = serde_json::json!({
        "source": f.path,
        "project": f.project,
        "size": size,
        "sha256": sha256,
    });
    let info_path = dir.join("info.json");
    fs::write(
        &info_path,
        serde_json::to_string_pretty(&info).expect("serializable"),
    )
    .map_err(|e| Error::io(&info_path, e))?;
    Ok(Backup {
        file: dest,
        size,
        sha256,
    })
}

/// `.dump` into a new file; an existing one is never written over.
pub fn export(shell: &dyn Shell, f: &SqliteFile, out: &Path) -> Result<u64> {
    if f.missing {
        return Err(fail(&f.path, "there is no file to export"));
    }
    let file = File::create_new(out).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            fail(out, "the file already exists: choose another name")
        } else {
            Error::io(out, e)
        }
    })?;
    let done = run(
        shell,
        Call {
            db: &f.path,
            flags: &["-readonly", "-cmd", ".timeout 5000"],
            command: Some(".dump"),
            stdin: None,
            stdout: Some(file),
        },
    )
    .and_then(|_| {
        if dump_failed(out)? {
            Err(fail(&f.path, "the dump stopped with errors"))
        } else {
            fs::metadata(out)
                .map(|m| m.len())
                .map_err(|e| Error::io(out, e))
        }
    });
    if done.is_err() {
        // The partial file this call created.
        let _ = fs::remove_file(out);
    }
    done
}

/// A `.dump` of a damaged database ends in `ROLLBACK; -- due to errors`.
fn dump_failed(path: &Path) -> Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let len = f.metadata().map_err(|e| Error::io(path, e))?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(200)))
        .map_err(|e| Error::io(path, e))?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail).map_err(|e| Error::io(path, e))?;
    Ok(String::from_utf8_lossy(&tail).contains("ROLLBACK; -- due to errors"))
}

/// Refuses to write anything that is not, right now, a database inside the
/// folder of its project.
fn writable(f: &SqliteFile) -> Result<()> {
    if f.missing {
        if f.path.exists() {
            return Err(Error::FileChanged {
                path: f.path.clone(),
            });
        }
        let parent = f.path.parent().unwrap_or(&f.folder);
        if parent != f.folder && !inside(parent, &f.folder) {
            return Err(fail(&f.path, "outside the folder of the project"));
        }
        return Ok(());
    }
    let link = fs::symlink_metadata(&f.path)
        .map_err(|e| Error::io(&f.path, e))?
        .file_type()
        .is_symlink();
    if f.outside || link || !inside(&f.path, &f.folder) {
        return Err(fail(
            &f.path,
            "outside the folder of its project: only backup and export",
        ));
    }
    if content(&f.path).map_err(|e| Error::io(&f.path, e))? == Content::Other {
        return Err(fail(&f.path, "not a SQLite database"));
    }
    if let Some(why) = recycle_bin_refuses(&f.path) {
        return Err(fail(&f.path, why));
    }
    Ok(())
}

/// Size and time of the file and of its `-wal`: a change during an import
/// means someone else wrote it.
fn stamp(path: &Path) -> Vec<Option<(u64, SystemTime)>> {
    [path.to_path_buf(), companion(path, "-wal")]
        .iter()
        .map(|p| {
            let m = fs::metadata(p).ok()?;
            Some((m.len(), m.modified().ok()?))
        })
        .collect()
}

/// `<file><suffix>-<ts>` beside the file, free.
fn beside(path: &Path, before: &str, suffix: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let ts = winapi::local_timestamp();
    let mut p = path.with_file_name(format!("{before}{name}.{suffix}-{ts}"));
    let mut n = 2;
    while p.exists() {
        p = path.with_file_name(format!("{before}{name}.{suffix}-{ts}-{n}"));
        n += 1;
    }
    p
}

/// Moves the file and its companions into one folder beside it, puts
/// `replacement` in its place and sends the folder to the Recycle Bin.
/// A file someone has open does not move: nothing is changed then. Returns
/// the folder when it could not go to the Recycle Bin.
fn swap(path: &Path, replacement: Option<&Path>, trash: &dyn Trash) -> Result<Option<PathBuf>> {
    let mut old: Vec<PathBuf> = Vec::new();
    if path.exists() {
        old.push(path.to_path_buf());
    }
    old.extend(
        COMPANIONS
            .iter()
            .map(|s| companion(path, s))
            .filter(|p| p.exists()),
    );
    let holder = beside(path, "", "wb-old");
    if !old.is_empty() {
        fs::create_dir(&holder).map_err(|e| Error::io(&holder, e))?;
    }
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let undo = |moved: &[(PathBuf, PathBuf)]| {
        for (from, to) in moved.iter().rev() {
            let _ = winapi::rename_no_replace(to, from);
        }
        let _ = fs::remove_dir(&holder);
    };
    for from in &old {
        let to = holder.join(from.file_name().unwrap_or_default());
        if let Err(e) = winapi::rename_no_replace(from, &to) {
            undo(&moved);
            return Err(fail(
                path,
                format!("the file is in use (close the programs that have it open): {e}"),
            ));
        }
        moved.push((from.clone(), to));
    }
    if let Some(new) = replacement
        && let Err(e) = winapi::rename_no_replace(new, path)
    {
        undo(&moved);
        return Err(Error::io(path, e));
    }
    if old.is_empty() {
        return Ok(None);
    }
    Ok(trash.trash(&holder).is_err().then_some(holder))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    pub backup: Option<PathBuf>,
    /// The old files, when the Recycle Bin did not take them.
    pub left: Option<PathBuf>,
}

/// A temporary database beside the file, thrown away when the work fails.
struct Temp<'a> {
    path: PathBuf,
    trash: &'a dyn Trash,
}

impl Drop for Temp<'_> {
    fn drop(&mut self) {
        // Gone when it took the place of the file.
        for p in std::iter::once(self.path.clone())
            .chain(COMPANIONS.iter().map(|s| companion(&self.path, s)))
        {
            if p.exists() {
                let _ = self.trash.trash(&p);
            }
        }
    }
}

fn copy_is_closed(path: &Path) -> Result<()> {
    if ["-wal", "-journal"]
        .iter()
        .any(|s| fs::metadata(companion(path, s)).is_ok_and(|m| m.len() > 0))
    {
        return Err(fail(path, "the copy was not closed cleanly"));
    }
    let _ = fs::remove_file(companion(path, "-shm"));
    let _ = fs::remove_file(companion(path, "-wal"));
    Ok(())
}

fn on_copy(shell: &dyn Shell, db: &Path, command: &str) -> Result<String> {
    run(
        shell,
        Call {
            db,
            flags: &[],
            command: Some(command),
            stdin: None,
            stdout: None,
        },
    )
}

/// Runs `sql` on a copy of the database and puts the copy in its place.
pub fn import(
    layout: &Layout,
    shell: &dyn Shell,
    f: &SqliteFile,
    sql: &Path,
    with_backup: bool,
    trash: &dyn Trash,
) -> Result<Changed> {
    writable(f)?;
    check_script(sql)?;
    let before = stamp(&f.path);
    let mut out = Changed::default();
    if with_backup && !f.missing {
        out.backup = Some(backup(layout, shell, f)?.file);
    }
    let temp = Temp {
        path: beside(&f.path, ".", "wb-import"),
        trash,
    };
    let wal = matches!(content(&f.path), Ok(Content::Database(h)) if h.wal);
    if !f.missing && !matches!(content(&f.path), Ok(Content::Empty)) {
        copy_into(shell, &f.path, &temp.path)?;
    }
    let input = File::open(sql).map_err(|e| Error::io(sql, e))?;
    let reply = shell.run(Call {
        db: &temp.path,
        flags: &["-safe"],
        command: None,
        stdin: Some(input),
        // A SELECT of the script would print rows.
        stdout: Some(
            File::options()
                .write(true)
                .open("NUL")
                .map_err(|e| Error::io("NUL", e))?,
        ),
    })?;
    if !reply.ok {
        return Err(fail(sql, safe_error(&reply.stderr)));
    }
    if on_copy(shell, &temp.path, "PRAGMA integrity_check;")?.trim() != "ok" {
        return Err(fail(&f.path, "the imported copy failed integrity_check"));
    }
    if wal {
        on_copy(shell, &temp.path, "PRAGMA journal_mode=WAL;")?;
    }
    copy_is_closed(&temp.path)?;
    if stamp(&f.path) != before {
        return Err(Error::FileChanged {
            path: f.path.clone(),
        });
    }
    out.left = swap(&f.path, Some(&temp.path), trash)?;
    Ok(out)
}

/// The statements that make an empty database with the settings of `h`.
fn empty_sql(h: &Header) -> String {
    let encoding = match h.encoding {
        2 => "UTF-16le",
        3 => "UTF-16be",
        _ => "UTF-8",
    };
    format!(
        "PRAGMA page_size={};PRAGMA encoding='{encoding}';PRAGMA auto_vacuum={};\
         PRAGMA application_id={};VACUUM;{}",
        h.page_size,
        h.auto_vacuum,
        h.application_id as i32,
        if h.wal {
            "PRAGMA journal_mode=WAL;"
        } else {
            ""
        }
    )
}

/// Swaps the database for an empty one with the same settings.
pub fn empty(
    layout: &Layout,
    shell: &dyn Shell,
    f: &SqliteFile,
    with_backup: bool,
    trash: &dyn Trash,
) -> Result<Changed> {
    writable(f)?;
    let header = match content(&f.path).map_err(|e| Error::io(&f.path, e))? {
        Content::Database(h) => h,
        _ => return Err(fail(&f.path, "already empty")),
    };
    let mut out = Changed::default();
    if with_backup {
        out.backup = Some(backup(layout, shell, f)?.file);
    }
    let temp = Temp {
        path: beside(&f.path, ".", "wb-empty"),
        trash,
    };
    on_copy(shell, &temp.path, &empty_sql(&header))?;
    copy_is_closed(&temp.path)?;
    out.left = swap(&f.path, Some(&temp.path), trash)?;
    Ok(out)
}

/// Sends the database and its companions to the Recycle Bin.
pub fn delete(
    layout: &Layout,
    shell: Option<&dyn Shell>,
    f: &SqliteFile,
    trash: &dyn Trash,
) -> Result<Changed> {
    writable(f)?;
    if f.missing {
        return Err(fail(&f.path, "there is no file to delete"));
    }
    let mut out = Changed::default();
    // A shell means "back it up first".
    if let Some(shell) = shell {
        out.backup = Some(backup(layout, shell, f)?.file);
    }
    out.left = swap(&f.path, None, trash)?;
    Ok(out)
}
