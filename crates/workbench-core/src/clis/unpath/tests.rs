use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::clis::find;
use crate::layout::Layout;
use crate::platform::env::ValueKind;
use crate::testing::{TestDir, TestKey, fake_cli_install};

struct World {
    t: TestDir,
    k: TestKey,
    l: Layout,
}

fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = Layout::new(t.path.join("root"));
    fs::create_dir_all(&l.root).unwrap();
    World {
        k: TestKey::new(tag),
        l,
        t,
    }
}

/// A folder outside the root with `names` in it.
fn folder(w: &World, name: &str, names: &[&str]) -> PathBuf {
    let d = w.t.path.join(name);
    fs::create_dir_all(&d).unwrap();
    for n in names {
        fs::write(d.join(n), "a program").unwrap();
    }
    d
}

fn plan_for(w: &World, id: &str, copy: &Path) -> UnpathPlan {
    plan(&w.l, &w.k.user(), &w.k.system(), find(id).unwrap(), copy).unwrap()
}

#[test]
fn only_a_managed_cli_installed_by_workbench_leaves_the_path() {
    let w = world("unpath-refusals");
    let other = folder(&w, "tools", &["kubectl.exe", "aws.exe"]);
    w.k.set_user_path(&other.display().to_string(), ValueKind::Sz);
    // Only detected: there would be no CLI left.
    let p = plan_for(&w, "aws", &other.join("aws.exe"));
    assert_eq!(p.refusal, Some(Refusal::NotManaged));
    // Managed, but not installed by Workbench.
    let p = plan_for(&w, "kubectl", &other.join("kubectl.exe"));
    assert_eq!(p.refusal, Some(Refusal::NotInstalled));

    let ours = fake_cli_install(&w.l, "kubectl", "1.35.0");
    // Not a program of this CLI, a missing one and the one of Workbench.
    assert_eq!(
        plan_for(&w, "kubectl", &other.join("aws.exe")).refusal,
        Some(Refusal::NotACopy)
    );
    assert_eq!(
        plan_for(&w, "kubectl", &w.t.path.join("gone").join("kubectl.exe")).refusal,
        Some(Refusal::NotACopy)
    );
    assert_eq!(
        plan_for(&w, "kubectl", &ours.join("kubectl.exe")).refusal,
        Some(Refusal::OfWorkbench)
    );
    // A folder with other programs never leaves: they would go with it.
    let p = plan_for(&w, "kubectl", &other.join("kubectl.exe"));
    assert_eq!(p.refusal, Some(Refusal::Shared));
    assert_eq!(p.others, vec!["aws.exe".to_string()]);
    assert!(p.user.is_noop() && p.system.is_empty());
    assert!(apply(&w.l, &p).is_err());
    // Out of the PATH.
    let away = folder(&w, "away", &["kubectl.exe"]);
    assert_eq!(
        plan_for(&w, "kubectl", &away.join("kubectl.exe")).refusal,
        Some(Refusal::NotOnPath)
    );
    // An alias of WinGet: a shared folder.
    let links = folder(&w, r"Microsoft\WinGet\Links", &["kubectl.exe"]);
    assert_eq!(
        plan_for(&w, "kubectl", &links.join("kubectl.exe")).refusal,
        Some(Refusal::Alias)
    );
}

#[test]
fn a_user_path_entry_leaves_with_a_backup_and_the_rest_stays() {
    let w = world("unpath-user");
    fake_cli_install(&w.l, "flyctl", "0.4.10");
    // The installer of flyctl: both names and its uninstaller, and a DLL.
    let fly = folder(
        &w,
        r".fly\bin",
        &["flyctl.exe", "fly.exe", "unins000.exe", "wintun.dll"],
    );
    let keep = folder(&w, "keep", &[]);
    let raw = format!("{};%FLYDIR%\\;{}", keep.display(), fly.display());
    crate::platform::env::write(
        &w.k.user(),
        "FLYDIR",
        &crate::platform::env::EnvValue {
            kind: ValueKind::Sz,
            raw: fly.display().to_string(),
        },
    )
    .unwrap();
    w.k.set_user_path(&raw, ValueKind::ExpandSz);

    let p = plan_for(&w, "flyctl", &fly.join("flyctl.exe"));
    assert_eq!(p.refusal, None, "{p:#?}");
    assert!(p.others.is_empty(), "{:?}", p.others);
    // Both spellings of the folder, as written; %VARS% stay unexpanded.
    assert_eq!(p.user.removed.len(), 2, "{:?}", p.user.removed);
    assert_eq!(p.user.new.raw, keep.display().to_string());
    assert_eq!(p.user.new.kind, ValueKind::ExpandSz);
    assert!(p.system.is_empty() && p.system_command().is_none());

    let backup = apply(&w.l, &p).unwrap().expect("a backup");
    assert!(backup.starts_with(w.l.data_dir().join("backup")));
    let now = crate::platform::env::read_path(&w.k.user()).unwrap();
    assert_eq!(now.raw, keep.display().to_string());
    assert_eq!(now.kind, ValueKind::ExpandSz);
    // The program stays where it is.
    assert!(fly.join("flyctl.exe").is_file() && fly.join("fly.exe").is_file());
    // A second apply of the same plan: the PATH changed.
    assert!(apply(&w.l, &p).is_err());
}

#[test]
fn a_system_path_entry_is_left_to_the_elevated_action() {
    let w = world("unpath-system");
    fake_cli_install(&w.l, "gh", "2.80.1");
    let msi = folder(&w, "GitHub CLI", &["gh.exe"]);
    w.k.set_system_path(
        &format!(r"C:\Windows\System32;{}\", msi.display()),
        ValueKind::ExpandSz,
    );
    w.k.set_user_path(r"C:\elsewhere", ValueKind::Sz);
    let p = plan_for(&w, "gh", &msi.join("gh.exe"));
    assert_eq!(p.refusal, None);
    assert!(p.user.is_noop());
    assert_eq!(p.system, vec![format!(r"{}\", msi.display())]);
    let cmd = p.system_command().unwrap();
    assert!(
        cmd.starts_with("wb admin run cli-system --cli gh --entry \""),
        "{cmd}"
    );
    // Nothing for the user PATH: no backup, nothing written.
    assert_eq!(apply(&w.l, &p).unwrap(), None);
    assert!(!w.l.data_dir().join("backup").exists());
}
