//! The native step of a loose `Workbench.exe` (phase 23): where the root is.
//! Only task dialogs and the folder picker: WebView2 does not open, so
//! nothing is written before there is a root.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use workbench_core::layout::DEFAULT_ROOT;
use workbench_core::root;

use crate::i18n::t;
use crate::picker::{self, Pick};
use crate::{dialog, tr};

/// Asks for the root when the executable is outside one. True: this process
/// is done (the copy in the root was started, or the user gave up).
pub fn run(args: &[String]) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    if args.iter().any(|a| a == "--root") {
        return false;
    }
    if root::is_unpacked_to_temp(&exe) {
        let texts = &t().first_run;
        dialog::error(&t().window.title, &texts.in_zip, &texts.in_zip_detail);
        return true;
    }
    if !root::is_loose(&exe) {
        return false;
    }
    let texts = &t().first_run;
    let default = Path::new(DEFAULT_ROOT);
    // The zip extracted in `C:\workbench`, as the README says: it is the
    // root, with nothing to ask. This process goes on and finds it, since the
    // profile is there now. Anywhere else (the Downloads folder that
    // "Extract All" offers) the question stays.
    if exe.parent().is_some_and(|d| release_in_default(d, default)) {
        return match root::ensure_structure(&root::resolve_dir(default)) {
            Ok(_) => false,
            Err(e) => {
                dialog::error(&t().window.title, &texts.failed, &e.to_string());
                true
            }
        };
    }
    let first = if root::is_root(default) {
        &texts.open_default
    } else {
        &texts.create_default
    };
    let mut options = vec![(
        tr!(*first, root = DEFAULT_ROOT),
        Some(default.to_path_buf()),
    )];
    // The zip extracted somewhere else: that folder is offered too.
    if let Some(here) = extracted_release(&exe, default) {
        let text = tr!(texts.use_here, root = here.display());
        options.push((text, Some(here)));
    }
    options.push((texts.choose.clone(), None));
    let radios: Vec<String> = options.iter().map(|o| o.0.clone()).collect();
    loop {
        let Some(choice) = dialog::choose_root(&radios) else {
            return true;
        };
        let dir: PathBuf = match options.get(choice).and_then(|o| o.1.clone()) {
            Some(d) => d,
            None => match picker::pick(None, texts.picker.clone(), Pick::Folder) {
                Some(d) => d,
                None => continue,
            },
        };
        if !root::is_root(&dir) {
            let problems = root::check_location(&dir);
            if !problems.is_empty() {
                let detail: Vec<String> = problems.iter().map(|p| p.message()).collect();
                dialog::error(&t().window.title, &texts.refused, &detail.join("\n\n"));
                continue;
            }
        }
        match prepare(&exe, &dir) {
            Ok(started) => {
                if let Err(e) = Command::new(&started).spawn() {
                    dialog::error(&t().window.title, &texts.failed, &e.to_string());
                }
                return true;
            }
            Err(e) => dialog::error(&t().window.title, &texts.failed, &e),
        }
    }
}

/// True when the release was extracted in `dir`, which is `default`, and the
/// place may be a root. A refused place goes to the question, which says why.
fn release_in_default(dir: &Path, default: &Path) -> bool {
    same_folder(dir, default)
        && root::is_release_layout(dir)
        && root::check_location(dir).is_empty()
}

/// The folder of the executable when the release was extracted there
/// (`bin\wb\wb.exe` beside it) and it is not `default`.
fn extracted_release(exe: &Path, default: &Path) -> Option<PathBuf> {
    let here = exe.parent()?;
    (!same_folder(here, default) && here.join(r"bin\wb\wb.exe").is_file())
        .then(|| here.to_path_buf())
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    norm(a) == norm(b)
}

/// The folders of the root, with this executable (and the `wb.exe` next to
/// it). What is there stays. Returns the `Workbench.exe` of the root.
fn prepare(exe: &Path, dir: &Path) -> Result<PathBuf, String> {
    let layout = root::resolve_dir(dir);
    root::ensure_structure(&layout).map_err(|e| e.to_string())?;
    let app = layout.workbench_exe();
    copy_if_missing(exe, &app).map_err(|e| e.to_string())?;
    if let Some(here) = exe.parent() {
        let beside = [here.join("wb.exe"), here.join(r"bin\wb\wb.exe")];
        if let Some(wb) = beside.iter().find(|p| p.is_file()) {
            copy_if_missing(wb, &layout.wb_dir().join("wb.exe")).map_err(|e| e.to_string())?;
        }
    }
    Ok(app)
}

fn copy_if_missing(from: &Path, to: &Path) -> io::Result<()> {
    if to.exists() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(from, to).map(|_| ())
}
