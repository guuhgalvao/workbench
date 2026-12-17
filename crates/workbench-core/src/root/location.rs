//! Where a root may live (phase 23, 11/12/2026): a folder of a local NTFS
//! disk, with the path in ASCII only and at most [`MAX_ROOT_LEN`] characters.
//!
//! Tested on 11/12/2026 with copies of the programs: with a space, PHP, Nginx,
//! MySQL, PostgreSQL, Python and the junctions work; with an accent or
//! ideograms, PHP (extensions), Nginx, MySQL and PostgreSQL fail. The length:
//! the deepest folder of a tool that does not read long paths is a Python
//! virtual environment (143 characters below the root), and 260 − 143 − 37 of
//! margin is 80. Node, npm and the Yarn cache go past 260 even in
//! `C:\workbench` and work because they use `\\?\` paths.

use std::path::Path;

use serde::Serialize;

use crate::platform::winapi::{self, VolumeInfo};

/// The longest path of a root, in characters.
pub const MAX_ROOT_LEN: usize = 80;

/// Why a folder cannot be a root. [`Problem::code`] is the code of the
/// message the interface shows; [`Problem::message`] is the English text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum Problem {
    /// A character outside ASCII (or a control character).
    RootNonAscii { found: String },
    /// More than [`MAX_ROOT_LEN`] characters.
    RootTooLong { len: usize, max: usize },
    /// Not a fixed disk: removable, network, optical.
    RootDriveType { kind: String },
    /// The file system has no junctions.
    RootNoJunctions { file_system: String },
    /// The root of a disk (`D:\`).
    RootDriveRoot,
    /// `Windows`, `Program Files` or `ProgramData`.
    RootSystem { folder: String },
    /// A OneDrive folder: the files may be online only.
    RootOnedrive,
    /// The `%TEMP%` of this user: only a test root lives there.
    RootTemp,
    /// A folder that has other things in it and is not a root.
    RootNotEmpty,
}

impl Problem {
    pub fn code(&self) -> &'static str {
        match self {
            Problem::RootNonAscii { .. } => "root-non-ascii",
            Problem::RootTooLong { .. } => "root-too-long",
            Problem::RootDriveType { .. } => "root-drive-type",
            Problem::RootNoJunctions { .. } => "root-no-junctions",
            Problem::RootDriveRoot => "root-drive-root",
            Problem::RootSystem { .. } => "root-system",
            Problem::RootOnedrive => "root-onedrive",
            Problem::RootTemp => "root-temp",
            Problem::RootNotEmpty => "root-not-empty",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Problem::RootNonAscii { found } => format!(
                "the path has a character outside ASCII ({found}): PHP, Nginx, MySQL and PostgreSQL do not open paths with accents; use only letters without accents, digits, spaces and - _ ."
            ),
            Problem::RootTooLong { len, max } => format!(
                "the path has {len} characters; the most is {max}, so that the deepest folders of the tools stay under the 260 characters some of them can read"
            ),
            Problem::RootDriveType { kind } => format!(
                "this is a {kind} disk; the root must be on a fixed local disk (the services and the junctions need it)"
            ),
            Problem::RootNoJunctions { file_system } => format!(
                "the file system ({file_system}) has no junctions, which the versions of the tools use; use an NTFS disk"
            ),
            Problem::RootDriveRoot => {
                "the root of a disk cannot be the Workbench root; use a folder, such as D:\\workbench"
                    .to_string()
            }
            Problem::RootSystem { folder } => {
                format!("{folder} belongs to Windows or to the installed programs; choose another folder")
            }
            Problem::RootOnedrive => {
                "a OneDrive folder may keep files online only and syncs the tools while they run; choose a folder outside OneDrive"
                    .to_string()
            }
            Problem::RootTemp => {
                "the temporary folder of Windows is cleaned and is used only for tests; choose another folder"
                    .to_string()
            }
            Problem::RootNotEmpty => {
                "the folder already has other things in it; choose an empty folder (or a new one)"
                    .to_string()
            }
        }
    }
}

/// What the check reads from the machine; the tests fill it by hand.
#[derive(Debug, Clone, Default)]
pub struct Place {
    pub volume: Option<VolumeInfo>,
    /// `%WINDIR%`, `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramData%`.
    pub system_folders: Vec<String>,
    /// `%OneDrive%`, `%OneDriveConsumer%`, `%OneDriveCommercial%`.
    pub onedrive: Vec<String>,
    /// `%TEMP%`, long names.
    pub temp: String,
}

impl Place {
    /// The machine this process runs on.
    pub fn machine(path: &Path) -> Place {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Place {
            volume: winapi::volume_info(path),
            system_folders: ["WINDIR", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"]
                .iter()
                .filter_map(|k| var(k))
                .collect(),
            onedrive: ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
                .iter()
                .filter_map(|k| var(k))
                .collect(),
            temp: std::env::temp_dir().to_string_lossy().into_owned(),
        }
    }
}

/// Every problem of `path` as a place for the root (empty: it may be one).
pub fn check_location(path: &Path) -> Vec<Problem> {
    check_location_in(path, &Place::machine(path))
}

/// [`check_location`] with the machine given.
pub fn check_location_in(path: &Path, place: &Place) -> Vec<Problem> {
    let mut out = Vec::new();
    let text = path.to_string_lossy();
    let text = text.trim_start_matches(r"\\?\");
    if let Some(c) = text.chars().find(|c| !c.is_ascii() || c.is_ascii_control()) {
        out.push(Problem::RootNonAscii {
            found: c.escape_unicode().to_string(),
        });
    }
    let len = text.trim_end_matches('\\').chars().count();
    if len > MAX_ROOT_LEN {
        out.push(Problem::RootTooLong {
            len,
            max: MAX_ROOT_LEN,
        });
    }
    let norm = norm(text);
    if is_drive_root(&norm) {
        out.push(Problem::RootDriveRoot);
    }
    if let Some(v) = &place.volume {
        if v.drive_type != 3 {
            out.push(Problem::RootDriveType {
                kind: drive_kind(v.drive_type).to_string(),
            });
        }
        if !v.reparse_points {
            out.push(Problem::RootNoJunctions {
                file_system: v.file_system.clone(),
            });
        }
    }
    if let Some(f) = place
        .system_folders
        .iter()
        .find(|f| inside(&norm, &self::norm(f)))
    {
        out.push(Problem::RootSystem { folder: f.clone() });
    }
    let onedrive_name = norm.split('\\').any(|c| c.starts_with("onedrive"));
    if onedrive_name || place.onedrive.iter().any(|o| inside(&norm, &self::norm(o))) {
        out.push(Problem::RootOnedrive);
    }
    if !place.temp.is_empty() && inside(&norm, &self::norm(&place.temp)) {
        out.push(Problem::RootTemp);
    }
    if !is_drive_root(&norm) && !super::is_root(path) && has_other_things(path) {
        out.push(Problem::RootNotEmpty);
    }
    out
}

fn norm(s: &str) -> String {
    s.replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// `a` is `b` or lies under it.
fn inside(a: &str, b: &str) -> bool {
    !b.is_empty() && (a == b || a.starts_with(&format!("{b}\\")))
}

fn is_drive_root(norm: &str) -> bool {
    let b = norm.as_bytes();
    norm.is_empty() || (b.len() == 2 && b[1] == b':')
}

fn drive_kind(t: u32) -> &'static str {
    match t {
        2 => "removable",
        4 => "network",
        5 => "optical",
        6 => "RAM",
        _ => "unknown",
    }
}

/// True when the folder exists and has something other than `desktop.ini` and
/// the files of the release (the zip extracted there: `Workbench.exe`,
/// `bin\wb\wb.exe` and, since 0.24, the license and the third-party notices
/// next to it).
fn has_other_things(path: &Path) -> bool {
    !only(path, &["desktop.ini", "Workbench.exe", "bin"])
        || !only(&path.join("bin"), &["wb"])
        || !only(
            &path.join(r"bin\wb"),
            &["wb.exe", "LICENSE.txt", "THIRD-PARTY-NOTICES.txt"],
        )
}

/// True when the folder has nothing outside `names` (or does not read).
fn only(dir: &Path, names: &[&str]) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return true;
    };
    rd.flatten().all(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        names.iter().any(|n| name.eq_ignore_ascii_case(n))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    #[test]
    fn an_extracted_release_is_not_other_things() {
        let t = TestDir::new("loc-release");
        let dir = t.path.join("wb");
        std::fs::create_dir_all(dir.join(r"bin\wb")).unwrap();
        std::fs::write(dir.join("Workbench.exe"), b"MZ").unwrap();
        std::fs::write(dir.join(r"bin\wb\wb.exe"), b"MZ").unwrap();
        assert!(!has_other_things(&dir));
        std::fs::create_dir_all(dir.join(r"bin\php")).unwrap();
        assert!(has_other_things(&dir));
        std::fs::remove_dir(dir.join(r"bin\php")).unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        assert!(has_other_things(&dir));
    }

    #[test]
    fn the_notices_of_the_release_are_not_other_things() {
        let t = TestDir::new("loc-release-notices");
        let dir = t.path.join("wb");
        std::fs::create_dir_all(dir.join(r"bin\wb")).unwrap();
        std::fs::write(dir.join("Workbench.exe"), b"MZ").unwrap();
        std::fs::write(dir.join(r"bin\wb\wb.exe"), b"MZ").unwrap();
        std::fs::write(dir.join(r"bin\wb\LICENSE.txt"), b"MIT").unwrap();
        std::fs::write(dir.join(r"bin\wb\THIRD-PARTY-NOTICES.txt"), b"x").unwrap();
        assert!(!has_other_things(&dir));
        // Only next to wb.exe: at the top they are other things.
        std::fs::write(dir.join("LICENSE.txt"), b"MIT").unwrap();
        assert!(has_other_things(&dir));
    }

    fn fixed() -> Place {
        Place {
            volume: Some(VolumeInfo {
                drive_type: 3,
                file_system: "NTFS".into(),
                reparse_points: true,
            }),
            system_folders: vec![
                r"C:\Windows".into(),
                r"C:\Program Files".into(),
                r"C:\Program Files (x86)".into(),
                r"C:\ProgramData".into(),
            ],
            onedrive: vec![r"C:\Users\Ana\OneDrive".into()],
            temp: r"C:\Users\Ana\AppData\Local\Temp".into(),
        }
    }

    fn codes(path: &str, place: &Place) -> Vec<&'static str> {
        check_location_in(Path::new(path), place)
            .iter()
            .map(Problem::code)
            .collect()
    }

    #[test]
    fn the_good_places_pass() {
        let p = fixed();
        assert!(codes(r"C:\workbench", &p).is_empty());
        assert!(codes(r"D:\dev tools\wb-1.2", &p).is_empty());
        assert!(codes(r"E:\Workbench", &p).is_empty());
    }

    #[test]
    fn each_refusal_has_its_own_code() {
        let p = fixed();
        assert_eq!(codes(r"C:\Users\João\workbench", &p), ["root-non-ascii"]);
        assert_eq!(codes(r"C:\ferramentas\桌面", &p), ["root-non-ascii"]);
        assert_eq!(codes("D:\\", &p), ["root-drive-root"]);
        assert_eq!(codes("D:", &p), ["root-drive-root"]);
        assert_eq!(codes(r"C:\Windows\wb", &p), ["root-system"]);
        assert_eq!(codes(r"C:\Program Files\wb", &p), ["root-system"]);
        assert_eq!(codes(r"c:\program files (x86)\wb", &p), ["root-system"]);
        assert_eq!(codes(r"C:\ProgramData\wb", &p), ["root-system"]);
        assert_eq!(codes(r"C:\Users\Ana\OneDrive\wb", &p), ["root-onedrive"]);
        assert_eq!(
            codes(r"C:\Users\Ana\OneDrive - Acme\wb", &p),
            ["root-onedrive"]
        );
        assert_eq!(
            codes(r"C:\Users\Ana\AppData\Local\Temp\wb", &p),
            ["root-temp"]
        );
        // The sibling of a system folder is not inside it.
        assert!(codes(r"C:\Windows2\wb", &p).is_empty());
    }

    #[test]
    fn the_length_is_eighty() {
        let p = fixed();
        let ok = format!(r"C:\{}", "a".repeat(MAX_ROOT_LEN - 3));
        assert_eq!(ok.len(), MAX_ROOT_LEN);
        assert!(codes(&ok, &p).is_empty());
        let long = format!("{ok}b");
        assert_eq!(codes(&long, &p), ["root-too-long"]);
    }

    #[test]
    fn the_disk_must_be_fixed_and_have_junctions() {
        let mut p = fixed();
        for (t, kind) in [(2, "removable"), (4, "network")] {
            p.volume.as_mut().unwrap().drive_type = t;
            assert_eq!(codes(r"E:\no-such-wb-root", &p), ["root-drive-type"]);
            let m = check_location_in(Path::new(r"E:\no-such-wb-root"), &p)[0].message();
            assert!(m.contains(kind), "{m}");
        }
        p.volume = Some(VolumeInfo {
            drive_type: 3,
            file_system: "FAT32".into(),
            reparse_points: false,
        });
        assert_eq!(codes(r"E:\no-such-wb-root", &p), ["root-no-junctions"]);
        // An unknown volume (Windows did not answer) is not refused here.
        p.volume = None;
        assert!(codes(r"E:\no-such-wb-root", &p).is_empty());
    }

    #[test]
    fn a_folder_with_other_things_is_refused_unless_it_is_a_root() {
        let t = TestDir::new("loc-notempty");
        let mut p = fixed();
        p.temp = String::new();
        let dir = t.path.join("x");
        std::fs::create_dir_all(&dir).unwrap();
        // Empty, or only desktop.ini: fine.
        assert!(check_location_in(&dir, &p).is_empty());
        std::fs::write(dir.join("desktop.ini"), b"").unwrap();
        assert!(check_location_in(&dir, &p).is_empty());
        std::fs::write(dir.join("notes.txt"), b"").unwrap();
        let c: Vec<_> = check_location_in(&dir, &p)
            .iter()
            .map(Problem::code)
            .collect();
        assert_eq!(c, ["root-not-empty"]);
        // The same folder, as a root: opening it is fine.
        std::fs::create_dir_all(dir.join(r"etc\php")).unwrap();
        std::fs::write(dir.join(r"etc\php\profile.json"), b"{}").unwrap();
        assert!(check_location_in(&dir, &p).is_empty());
    }

    #[test]
    fn the_messages_say_what_to_do() {
        let p = fixed();
        for path in [r"C:\Users\João\w", "D:\\", r"C:\Windows\w"] {
            for pr in check_location_in(Path::new(path), &p) {
                assert!(pr.message().len() > 30, "{}", pr.code());
            }
        }
    }

    #[test]
    fn the_real_machine_answers_for_c() {
        let v = winapi::volume_info(Path::new(r"C:\")).expect("volume of C:");
        assert_eq!(v.drive_type, 3);
        assert!(v.reparse_points);
        // A folder that does not exist yet has a volume too.
        assert!(winapi::volume_info(Path::new(r"C:\no\such\folder")).is_some());
    }
}
