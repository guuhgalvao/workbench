use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::error::{Error, Result};
use crate::platform::env::ValueKind;
use crate::platform::exec::{Output, Runner};
use crate::shell::{self as hook, ShellEnv, ShellHost};
use crate::testing::{TestDir, TestKey, fake_build, install_profile};

const BUILD: &str = "php-8.3.36-1-nts-Win32-vs16-x64";

/// Nothing is run: a test root has no Python.
struct NoRunner;

impl Runner for NoRunner {
    fn run(&self, exe: &Path, _: &[String], _: &[(String, String)]) -> Result<Output> {
        panic!("{} must not run", exe.display())
    }
    fn file_version(&self, _: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }
}

/// The temporary folder by its long names, as a real root has.
fn base(t: &TestDir) -> PathBuf {
    crate::platform::winapi::long_path(&t.path)
}

fn me() -> Identity {
    Identity {
        machine: "m".into(),
        user: "u".into(),
    }
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

/// A root in `<t>\a` with a PHP, its junction, its files and the record, and
/// the registry of its user integrated with it.
fn integrated(t: &TestDir, key: &TestKey) -> Layout {
    let l = Layout::new(base(t).join("a"));
    fs::create_dir_all(&l.root).unwrap();
    install_profile(&l);
    let build = fake_build(&l, BUILD, None);
    let forward = s(&l.root).replace('\\', "/");
    fs::write(
        build.join("php.ini"),
        format!("error_log = \"{forward}/data/logs/php_errors.log\"\n; by hand\n"),
    )
    .unwrap();
    junction::ensure(&l.current_link(), &build).unwrap();
    fs::create_dir_all(l.data_dir()).unwrap();
    fs::write(
        l.sites_path(),
        serde_json::json!({ "schemaVersion": 1, "roots": [s(&l.root.join("www"))] }).to_string(),
    )
    .unwrap();
    fs::create_dir_all(l.wb_dir()).unwrap();
    fs::write(l.wb_dir().join("wb.exe"), b"MZ").unwrap();
    write_record(&l, &me()).unwrap();
    key.set_user_path(
        &format!(r"C:\Windows;{};{}", s(&l.current_link()), s(&l.wb_dir())),
        ValueKind::ExpandSz,
    );
    env::write(
        &key.user(),
        "COMPOSER_HOME",
        &EnvValue {
            kind: ValueKind::Sz,
            raw: s(&l.composer_home()),
        },
    )
    .unwrap();
    autostart::enable(&key.system(), &l.workbench_exe(), false).unwrap();
    l
}

/// The `system` test key stands for the `Run` key.
fn keys<'a>(user: &'a EnvKey, run: &'a EnvKey) -> Keys<'a> {
    Keys {
        user,
        run,
        shell: None,
    }
}

/// The registry of the test, as text.
fn registry(key: &TestKey) -> Vec<Vec<(String, String)>> {
    vec![
        env::list(&key.user()).unwrap(),
        env::list(&key.system()).unwrap(),
    ]
}

fn ini(l: &Layout) -> String {
    fs::read_to_string(l.php_dir().join(BUILD).join("php.ini")).unwrap()
}

fn target(l: &Layout) -> PathBuf {
    match junction::read(&l.current_link()).unwrap() {
        LinkState::Junction(t) | LinkState::Dangling(t) => t,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_moved_root_is_repaired_and_the_repair_is_undone() {
    let t = TestDir::new("root-moved");
    let key = TestKey::new("root-moved");
    let (user, run) = (key.user(), key.system());
    let old = integrated(&t, &key);
    assert_eq!(status(&old, &me()), Status::Same);
    let l = Layout::new(base(&t).join("b"));
    fs::rename(&old.root, &l.root).unwrap();
    let before = registry(&key);
    let ini_before = ini(&l);
    assert_eq!(
        status(&l, &me()),
        Status::Moved {
            from: old.root.clone()
        }
    );

    let k = keys(&user, &run);
    let plan = plan_repair(&l, &me(), None, &k).unwrap();
    assert_eq!(plan.links.len(), 1, "{plan:?}");
    let out = apply(&l, &plan, &k, &NoRunner, &me()).unwrap();
    assert!(out.changed_environment);

    assert_eq!(target(&l), l.php_dir().join(BUILD));
    let forward = s(&l.root).replace('\\', "/");
    assert!(ini(&l).contains(&forward) && ini(&l).contains("; by hand"));
    let sites = fs::read_to_string(l.sites_path()).unwrap();
    assert!(sites.contains(&s(&l.root).replace('\\', r"\\")), "{sites}");
    let path = env::read_path(&user).unwrap();
    assert_eq!(path.kind, ValueKind::ExpandSz);
    assert_eq!(
        path.raw,
        format!(r"C:\Windows;{};{}", s(&l.current_link()), s(&l.wb_dir()))
    );
    let home = env::read(&user, "COMPOSER_HOME").unwrap().unwrap();
    assert_eq!(home.raw, s(&l.composer_home()));
    assert_eq!(
        autostart::status(&run, &l.workbench_exe()).unwrap(),
        Autostart::On
    );
    assert_eq!(status(&l, &me()), Status::Same);
    assert!(plan_repair(&l, &me(), None, &k).unwrap().is_noop());

    let undo = plan_undo(&l, &out.backup.unwrap()).unwrap();
    // The old folder is gone: the junction stays where it points now.
    assert_eq!(undo.links_kept, [l.current_link()]);
    apply_undo(&l, &undo, &k).unwrap();
    assert_eq!(registry(&key), before);
    assert_eq!(ini(&l), ini_before);
    assert_eq!(
        status(&l, &me()),
        Status::Moved {
            from: old.root.clone()
        }
    );
}

/// What a copy of the folder gives: the files, and a junction that still
/// points into the original.
fn copy_of(old: &Layout, to: PathBuf) -> Layout {
    fn copy(a: &Path, b: &Path) {
        fs::create_dir_all(b).unwrap();
        for e in fs::read_dir(a).unwrap().flatten() {
            let (from, to) = (e.path(), b.join(e.file_name()));
            if junction::is_reparse_point(&from) {
                let LinkState::Junction(t) = junction::read(&from).unwrap() else {
                    panic!("junction");
                };
                junction::ensure(&to, &t).unwrap();
            } else if from.is_dir() {
                copy(&from, &to);
            } else {
                fs::copy(&from, &to).unwrap();
            }
        }
    }
    copy(&old.root, &to);
    Layout::new(to)
}

#[test]
fn a_copy_changes_only_itself_until_it_is_picked() {
    let t = TestDir::new("root-copied");
    let key = TestKey::new("root-copied");
    let (user, run) = (key.user(), key.system());
    let old = integrated(&t, &key);
    let l = copy_of(&old, base(&t).join("copy"));
    let before = registry(&key);
    let original = ini(&old);
    assert_eq!(
        status(&l, &me()),
        Status::Copied {
            from: old.root.clone()
        }
    );
    // Not before the repair: its junction still points into the original.
    assert!(plan_integrate_here(&l, &keys(&user, &run)).is_err());
    // Without a record, a copy is never taken for the integrated root.
    assert!(!record_if_integrated(&l, &user).unwrap());

    let k = keys(&user, &run);
    let plan = plan_repair(&l, &me(), None, &k).unwrap();
    assert!(!plan.has_registry(), "{plan:?}");
    apply(&l, &plan, &k, &NoRunner, &me()).unwrap();
    assert_eq!(target(&l), l.php_dir().join(BUILD));
    assert_eq!(target(&old), old.php_dir().join(BUILD));
    assert_eq!(ini(&old), original);
    assert_eq!(registry(&key), before);

    // Picking this one rewrites the registry, and only the registry.
    let here = plan_integrate_here(&l, &k).unwrap();
    assert_eq!(here.from, old.root);
    assert!(here.files.is_empty() && here.links.is_empty());
    apply(&l, &here, &k, &NoRunner, &me()).unwrap();
    assert_eq!(integrated_root(&user), Some(l.root.clone()));
    assert_eq!(
        autostart::status(&run, &l.workbench_exe()).unwrap(),
        Autostart::On
    );
}

#[test]
fn another_pc_is_told_apart() {
    let t = TestDir::new("root-other-pc");
    let key = TestKey::new("root-other-pc");
    let (user, run) = (key.user(), key.system());
    let l = integrated(&t, &key);
    let there = Identity {
        machine: "other".into(),
        user: "u".into(),
    };
    assert_eq!(status(&l, &there), Status::OtherPc { from: None });
    let k = keys(&user, &run);
    let plan = plan_repair(&l, &there, None, &k).unwrap();
    assert!(plan.record);
    assert!(plan.followups.iter().any(|f| f.code == "other-pc"));
    apply(&l, &plan, &k, &NoRunner, &there).unwrap();
    assert_eq!(status(&l, &there), Status::Same);
}

#[test]
fn a_current_that_became_a_folder_is_left_alone() {
    let t = TestDir::new("root-folder");
    let key = TestKey::new("root-folder");
    let (user, run) = (key.user(), key.system());
    let old = integrated(&t, &key);
    let l = Layout::new(base(&t).join("b"));
    fs::rename(&old.root, &l.root).unwrap();
    // As a copy that followed the junction would leave it.
    fs::remove_dir(l.current_link()).unwrap();
    fs::create_dir_all(l.current_link()).unwrap();
    fs::write(l.current_link().join("php.exe"), b"MZ").unwrap();
    let line = Tool::Python.dir(&l).join("3.13");
    fs::create_dir_all(&line).unwrap();

    let k = keys(&user, &run);
    let plan = plan_repair(&l, &me(), None, &k).unwrap();
    assert!(plan.links.is_empty());
    let folders: Vec<&str> = plan
        .followups
        .iter()
        .filter(|f| f.code == "junction-folder")
        .map(|f| f.subject.as_str())
        .collect();
    assert_eq!(folders.len(), 2, "{folders:?}");
    apply(&l, &plan, &k, &NoRunner, &me()).unwrap();
    assert!(l.current_link().join("php.exe").is_file());
}

#[test]
fn a_file_or_a_variable_changed_after_the_plan_refuses_it_whole() {
    let t = TestDir::new("root-changed");
    let key = TestKey::new("root-changed");
    let (user, run) = (key.user(), key.system());
    let old = integrated(&t, &key);
    let l = Layout::new(base(&t).join("b"));
    fs::rename(&old.root, &l.root).unwrap();
    let k = keys(&user, &run);
    let plan = plan_repair(&l, &me(), None, &k).unwrap();
    fs::write(l.sites_path(), "{}").unwrap();
    let before = registry(&key);
    let err = apply(&l, &plan, &k, &NoRunner, &me()).unwrap_err();
    assert!(matches!(err, Error::FileChanged { .. }), "{err}");
    assert_eq!(registry(&key), before);
    assert_eq!(target(&l), old.php_dir().join(BUILD));
}

#[test]
fn integrating_a_moved_root_does_not_hide_the_move() {
    let t = TestDir::new("root-integrate");
    let key = TestKey::new("root-integrate");
    key.set_system_path(r"C:\Windows", ValueKind::ExpandSz);
    let old = integrated(&t, &key);
    let l = Layout::new(base(&t).join("b"));
    fs::rename(&old.root, &l.root).unwrap();
    let plan = crate::integration::plan_integrate(&l, &key.user(), &key.system()).unwrap();
    crate::integration::apply_integrate(&l, &plan, &Default::default()).unwrap();
    assert_eq!(
        status(&l, &Identity::current()).from(),
        Some(old.root.as_path())
    );
}

/// The text rewrite gives what generating the files again would give, and the
/// PowerShell profile, PEP 514, pnpm links and `my.ini` are covered.
#[test]
fn the_rewritten_files_equal_the_generated_ones() {
    let t = TestDir::new("root-equal");
    let key = TestKey::new("root-equal");
    let (user, run) = (key.user(), key.system());
    let old = integrated(&t, &key);
    let shell = ShellEnv {
        documents: base(&t).join("docs"),
        isolated: true,
        pwsh: false,
    };
    // The hook, the MySQL and Nginx configuration and a Python in the registry.
    let hosts = [ShellHost::Powershell];
    let install = hook::plan_install(&old, &shell, &hosts).unwrap();
    hook::apply_hook(&old, &shell, &install).unwrap();
    let ini = crate::db::mysql_data::plan_config(&old, Some(3306)).unwrap();
    crate::db::mysql_data::apply_config(&old, &ini).unwrap();
    let nginx = crate::web::nginxconf::plan(&old).unwrap();
    for (name, text) in &nginx.files {
        let p = old.root.join(r"etc\nginx").join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let python = Tool::Python.dir(&old).join("python-3.13.1-win-x64");
    fs::create_dir_all(python.join("Scripts")).unwrap();
    fs::write(python.join("python.exe"), b"MZ").unwrap();
    let line = Tool::Python.dir(&old).join("3.13");
    junction::ensure(&line, &python).unwrap();
    pep514::sync(
        &old,
        &[pep514::Entry {
            tag: "3.13".into(),
            version: "3.13.1".into(),
            install_path: line,
        }],
    )
    .unwrap();
    // A pnpm project: an absolute junction inside node_modules.
    let module = old.root.join(r"apps\shop\node_modules");
    let store = module.join(r".pnpm\left-pad");
    fs::create_dir_all(&store).unwrap();
    junction::ensure(&module.join("left-pad"), &store).unwrap();

    let l = Layout::new(base(&t).join("b"));
    fs::rename(&old.root, &l.root).unwrap();
    let k = Keys {
        user: &user,
        run: &run,
        shell: Some(&shell),
    };
    let plan = plan_repair(&l, &me(), None, &k).unwrap();
    assert_eq!(plan.pep514_tags, ["3.13"]);
    assert!(plan.profile.is_some(), "{plan:?}");
    assert!(plan.followups.iter().any(|f| f.code == "node-modules"));
    let out = apply(&l, &plan, &k, &NoRunner, &me()).unwrap();

    let status = hook::hook_status(&l, &shell).unwrap();
    assert_eq!(status.script_state, "current");
    assert!(status.hosts[0].current);
    let ini = crate::db::mysql_data::plan_config(&l, None).unwrap();
    assert!(ini.hunks.is_empty(), "{:?}", ini.hunks);
    let nginx = crate::web::nginxconf::plan(&l).unwrap();
    assert!(nginx.changes.is_empty(), "{:?}", nginx.changes);
    let entries = pep514::read(&l).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].install_path, Tool::Python.dir(&l).join("3.13"));
    assert!(pep514::read(&l.at(&old.root)).unwrap().is_empty());

    let dir = out.backup.unwrap();
    // A file changed after the repair stops the undo.
    let sites = fs::read_to_string(l.sites_path()).unwrap();
    fs::write(l.sites_path(), "{}").unwrap();
    let undo = plan_undo(&l, &dir).unwrap();
    assert!(apply_undo(&l, &undo, &k).is_err());
    fs::write(l.sites_path(), sites).unwrap();
    apply_undo(&l, &undo, &k).unwrap();
    assert_eq!(pep514::read(&l.at(&old.root)).unwrap().len(), 1);
    assert!(pep514::read(&l).unwrap().is_empty());
    pep514::clear(&l.at(&old.root)).unwrap();
}

/// Answers `nginx -t` with a refusal or with success.
struct Nginx(bool);

impl Runner for Nginx {
    fn run(&self, exe: &std::path::Path, _: &[String], _: &[(String, String)]) -> Result<Output> {
        assert!(exe.ends_with("nginx.exe") && exe.is_file(), "{exe:?}");
        Ok(Output {
            code: i32::from(!self.0),
            stdout: String::new(),
            stderr: if self.0 {
                "test is successful".into()
            } else {
                "[emerg] refused".into()
            },
        })
    }
    fn file_version(&self, _: &std::path::Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }
}

#[test]
fn a_configuration_nginx_refuses_refuses_the_whole_repair() {
    let t = TestDir::new("root-nginx");
    let key = TestKey::new("root-nginx");
    let (user, run) = (key.user(), key.system());
    let old = integrated(&t, &key);
    let version = Tool::Nginx.dir(&old).join("nginx-1.28.0");
    fs::create_dir_all(&version).unwrap();
    fs::write(version.join("nginx.exe"), b"MZ").unwrap();
    junction::ensure(&Tool::Nginx.dir(&old).join("current"), &version).unwrap();
    let nginx = crate::web::nginxconf::plan(&old).unwrap();
    for (name, text) in &nginx.files {
        let p = old.nginx_conf_dir().join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let l = Layout::new(base(&t).join("b"));
    fs::rename(&old.root, &l.root).unwrap();
    let k = Keys {
        user: &user,
        run: &run,
        shell: None,
    };
    let conf = l.nginx_conf_dir().join("nginx.conf");
    let before = fs::read(&conf).unwrap();
    let sites = fs::read(l.sites_path()).unwrap();
    let plan = plan_repair(&l, &me(), None, &k).unwrap();
    let e = apply(&l, &plan, &k, &Nginx(false), &me()).unwrap_err();
    assert!(e.to_string().contains("refused"), "{e}");
    assert_eq!(fs::read(&conf).unwrap(), before);
    assert_eq!(fs::read(l.sites_path()).unwrap(), sites);
    apply(&l, &plan, &k, &Nginx(true), &me()).unwrap();
    assert_ne!(fs::read(&conf).unwrap(), before);
}
