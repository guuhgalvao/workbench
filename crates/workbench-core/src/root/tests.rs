use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::platform::env::{self, EnvValue, Hive, ValueKind};
use crate::testing::TestDir;

fn touch(p: &Path) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b"").unwrap();
}

/// A folder that is not a test location (not in %TEMP%, no marker, no
/// `target`): inside the repository, removed on drop.
struct Outside(PathBuf);

impl Outside {
    fn new(tag: &str) -> Self {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join(".root-tests-tmp")
            .join(format!("{tag}-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Outside(fs::canonicalize(&p).unwrap())
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_flag_wins_and_is_a_test_root() {
    let f = resolve(Some(Path::new(r"D:\anywhere")), None);
    assert_eq!(f.source, Source::Flag);
    assert!(!f.layout.is_real());
    assert_eq!(f.layout.root, Path::new(r"D:\anywhere"));
}

#[test]
fn nothing_found_is_the_default_real_root() {
    let f = resolve(None, Some(Path::new(r"C:\Users\x\Downloads\Workbench.exe")));
    assert_eq!(f.source, Source::Default);
    assert!(f.layout.is_real());
    assert_eq!(f.layout.root, Path::new(DEFAULT_ROOT));
    // No executable known: the same.
    assert_eq!(resolve(None, None).source, Source::Default);
}

#[test]
fn an_executable_in_target_uses_the_default_root() {
    let t = TestDir::new("root-target");
    let root = t.path.join("target").join("release");
    touch(&root.join("Workbench.exe"));
    touch(&root.join(r"etc\php\profile.json"));
    let f = resolve(None, Some(&root.join("Workbench.exe")));
    assert_eq!(f.source, Source::Default);
}

#[test]
fn the_executable_in_the_root_and_the_wb_in_bin_find_it() {
    let o = Outside::new("exe");
    touch(&o.0.join(r"etc\php\profile.json"));
    let ws = o.0.join("Workbench.exe");
    let wb = o.0.join(r"bin\wb\wb.exe");
    for exe in [&ws, &wb, &o.0.join(r"bin\wb\Workbench.exe")] {
        let f = resolve(None, Some(exe));
        assert_eq!(f.source, Source::Executable, "{exe:?}");
        assert_eq!(f.layout.root, o.0);
        assert!(f.layout.is_real(), "a real root outside C:\\workbench");
    }
    // Not a root (no profile, no settings): not found, and not real either.
    let n = Outside::new("not-a-root");
    let f = resolve(None, Some(&n.0.join("Workbench.exe")));
    assert_eq!(f.source, Source::Default);
}

#[test]
fn a_marker_or_the_temp_folder_makes_a_test_root() {
    // In %TEMP%: a test root even when it is still empty.
    let t = TestDir::new("root-temp");
    let r = t.path.join("root");
    fs::create_dir_all(&r).unwrap();
    let f = resolve(None, Some(&r.join(r"bin\wb\wb.exe")));
    assert_eq!(f.source, Source::Executable);
    assert!(!f.layout.is_real());
    // With the marker, outside %TEMP% too (a wb.exe called by a launcher
    // with no flag at all stays a test).
    let o = Outside::new("marker");
    touch(&o.0.join(MARKER));
    fs::write(o.0.join(MARKER), b"{}").unwrap();
    let f = resolve(None, Some(&o.0.join(r"bin\wb\wb.exe")));
    assert!(!f.layout.is_real());
    assert!(!resolve_dir(&o.0).is_real());
    // The Yarn launcher folder without a marker is a real root.
    let p = Outside::new("plain");
    assert!(resolve_dir(&p.0).is_real());
}

#[test]
fn a_test_root_without_keys_refuses_the_real_registry() {
    let t = TestDir::new("root-nokeys");
    let l = t.layout();
    let e = env_for(&l, TestEnv::default()).unwrap();
    for key in [&e.user, &e.run] {
        assert_eq!(key.hive, Hive::Refused);
        assert!(key.is_test());
        assert_eq!(env::read(key, "Path").unwrap(), None);
        let v = EnvValue {
            kind: ValueKind::Sz,
            raw: "x".into(),
        };
        assert!(matches!(
            env::write(key, "Path", &v),
            Err(crate::Error::TestRootRealKey)
        ));
        assert!(matches!(
            env::remove(key, "Path"),
            Err(crate::Error::TestRootRealKey)
        ));
    }
    // The system key is only read.
    assert_eq!(e.system.hive, Hive::LocalMachine);
    assert!(e.home.is_none());
}

#[test]
fn the_marker_gives_the_keys_and_the_flags_win() {
    let t = TestDir::new("root-marker");
    let l = t.layout();
    fs::create_dir_all(l.root.join("etc")).unwrap();
    fs::write(
        l.root.join(MARKER),
        r#"{"userEnvKey":"Software\\WorkbenchTest\\m-user","runKey":"HKCU\\Software\\WorkbenchTest\\m-run","home":"X:\\fake-home"}"#,
    )
    .unwrap();
    let e = env_for(&l, TestEnv::default()).unwrap();
    assert_eq!(e.user.subkey, r"Software\WorkbenchTest\m-user");
    assert_eq!(e.run.subkey, r"Software\WorkbenchTest\m-run");
    assert_eq!(e.home.as_deref(), Some(Path::new(r"X:\fake-home")));
    let e = env_for(
        &l,
        TestEnv {
            user_env_key: Some(r"Software\WorkbenchTest\flag-user".into()),
            ..TestEnv::default()
        },
    )
    .unwrap();
    assert_eq!(e.user.subkey, r"Software\WorkbenchTest\flag-user");
    assert_eq!(e.run.subkey, r"Software\WorkbenchTest\m-run");
    // A key outside the test area is refused, marker or flag.
    fs::write(l.root.join(MARKER), r#"{"userEnvKey":"Environment"}"#).unwrap();
    assert!(env_for(&l, TestEnv::default()).is_err());
}

#[test]
fn a_real_root_has_the_real_keys_and_no_fake_home() {
    let o = Outside::new("real-env");
    let l = resolve_dir(&o.0);
    assert!(l.is_real());
    let e = env_for(&l, TestEnv::default()).unwrap();
    assert_eq!(e.user, EnvKey::user());
    assert_eq!(e.run, autostart::run_key());
    // A fake profile only makes sense in a test root.
    let bad = TestEnv {
        home: Some(PathBuf::from(r"X:\h")),
        ..TestEnv::default()
    };
    assert!(matches!(
        env_for(&l, bad),
        Err(crate::Error::HomeNeedsTestRoot)
    ));
    // A fake key on a real root is allowed (the fake-env scripts).
    let f = TestEnv {
        user_env_key: Some(r"Software\WorkbenchTest\only".into()),
        ..TestEnv::default()
    };
    assert!(env_for(&l, f).unwrap().user.is_test());
}

/// One test for each place that reaches outside the root: a test root never
/// gets the real one (phase 23, rule 6).
#[test]
fn a_test_root_never_reaches_the_real_environment() {
    let t = TestDir::new("root-places");
    let l = t.layout();
    assert!(!l.is_real());
    // The Git config and the SSH keys.
    let g = crate::git::GitEnv::for_layout(&l, None).unwrap();
    assert!(g.isolated);
    assert!(g.home.starts_with(&l.root), "{:?}", g.home);
    // The PowerShell profile.
    let s = crate::shell::ShellEnv::for_layout(&l, None).unwrap();
    assert!(s.isolated);
    assert!(s.documents.starts_with(&l.root), "{:?}", s.documents);
    // The profile of the Java and Android reading.
    let h = crate::integration::java_env::profile_home(&l, None);
    assert!(h.starts_with(&l.root), "{h:?}");
    // The PEP 514 key.
    let k = crate::tools::pep514::company_key(&l);
    assert!(k.starts_with(r"Software\WorkbenchTest\"), "{k}");
    // The hosts file, and the Laragon of the machine.
    let hosts = crate::doctor::hosts_path(&l);
    assert!(hosts.starts_with(&l.root), "{hosts:?}");
    let laragon = crate::doctor::laragon_ini(&l);
    assert!(laragon.starts_with(&l.root), "{laragon:?}");
    // The hook of the terminal calls `wb` with the root.
    let hook = String::from_utf8_lossy(&crate::shell::hook_script(&l)).to_string();
    assert!(hook.contains("'--root'"));
    // The user and Run keys.
    let e = env_for(&l, TestEnv::default()).unwrap();
    assert!(e.user.is_test() && e.run.is_test());
}

#[test]
fn an_executable_outside_a_root_is_loose() {
    let t = crate::testing::TestDir::new("root-loose");
    // A folder in %TEMP% counts as a test root: a path that is not there.
    assert!(is_loose(Path::new(r"X:\Downloads\Workbench.exe")));
    assert!(!is_loose(Path::new(
        r"X:\repo\target\release\Workbench.exe"
    )));
    assert!(!is_loose(&t.path.join("Workbench.exe")));
}

#[test]
fn the_extracted_zip_is_a_place_for_the_root_and_becomes_one() {
    let t = TestDir::new("root-release");
    let dir = t.path.join("workbench");
    touch(&dir.join("Workbench.exe"));
    assert!(!is_release_layout(&dir), "without bin\\wb\\wb.exe");
    touch(&dir.join(r"bin\wb\wb.exe"));
    assert!(is_release_layout(&dir));
    assert!(!is_root(&dir));
    // The files of the zip do not make the folder "not empty" (the length of
    // the folder of the test is not the point here).
    let place = Place {
        volume: None,
        system_folders: vec![],
        onedrive: vec![],
        temp: String::new(),
    };
    let problems = check_location_in(&dir, &place);
    assert!(!problems.contains(&Problem::RootNotEmpty), "{problems:?}");
    touch(&dir.join("notes.txt"));
    assert!(check_location_in(&dir, &place).contains(&Problem::RootNotEmpty));
    fs::remove_file(dir.join("notes.txt")).unwrap();
    // What the app does then: the root is built and found from then on.
    ensure_structure(&resolve_dir(&dir)).unwrap();
    assert!(is_root(&dir));
}

#[test]
fn an_exe_unpacked_from_the_zip_is_told_apart() {
    let t = crate::testing::TestDir::new("root-unpacked");
    let dir = t.path.join("Temp1_workbench.zip");
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("Workbench.exe");
    assert!(is_unpacked_to_temp(&exe));
    std::fs::create_dir_all(dir.join("etc")).unwrap();
    std::fs::write(dir.join(MARKER), "{}").unwrap();
    assert!(!is_unpacked_to_temp(&exe));
    assert!(!is_unpacked_to_temp(Path::new(r"D:\wb\Workbench.exe")));
}
