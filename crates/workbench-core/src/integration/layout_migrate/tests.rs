use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
use crate::php::catalog::{self, Refresh};
use crate::php::install::{Installer, install, plan_install};
use crate::platform::env::ValueKind;
use crate::testing::{FakePhp, TestDir, TestKey, fake_catalog, fake_node_install, install_profile};

const A: &str = "php-8.3.36-1-nts-Win32-vs16-x64";

struct Env {
    t: TestDir,
    l: Layout,
    k: TestKey,
    fetcher: DirFetcher,
    trash: FolderTrash,
    php: FakePhp,
}

impl Env {
    fn tools(&self) -> Tools<'_> {
        Tools {
            fetcher: &self.fetcher,
            trash: &self.trash,
            progress: &NoProgress,
        }
    }
    fn ini(&self) -> String {
        fs::read_to_string(self.l.php_dir().join(A).join("php.ini")).unwrap()
    }
    fn profile_path(&self, key: &str) -> String {
        profile::load(&self.l.profile_path())
            .unwrap()
            .paths
            .get(key)
            .unwrap()
            .to_string()
    }
    fn var(&self, name: &str) -> Option<String> {
        env::read(&self.k.user(), name).unwrap().map(|v| v.raw)
    }
}

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// A root from before phase 16: the profile with the old paths (and
/// `custom` changed by hand), one build written from it, the old folders.
fn old_root(tag: &str, custom: Option<(&str, &str)>) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    install_profile(&l);
    let mut p = profile::load(&l.profile_path()).unwrap();
    for (key, old, _) in PROFILE_PATHS {
        p.paths.insert(*key, *old);
    }
    if let Some((k, v)) = custom {
        p.paths.insert(k, v);
    }
    fs::write(l.profile_path(), profile::to_text(&p)).unwrap();
    let srv = t.path.join("server");
    fake_catalog(&srv, &[A], &[], &["8.3"]);
    let e = Env {
        k: TestKey::new(tag),
        fetcher: DirFetcher { dir: srv },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        php: FakePhp::default(),
        l,
        t,
    };
    let c = catalog::load(&e.l, &e.fetcher, Refresh::Always).unwrap();
    let ins = Installer {
        layout: &e.l,
        tools: e.tools(),
        php: &e.php,
    };
    install(&ins, &plan_install(&e.l, &c, "8.3").unwrap()).unwrap();
    e
}

#[test]
fn migrates_an_old_root_and_undoes_it() {
    let e = old_root("lm-full", None);
    let (l, data, tmp) = (&e.l, e.l.data_dir(), e.l.tmp_dir());
    assert!(e.ini().contains("/tmp/php_errors.log"));
    write(&data.join(r"npm-cache\_cacache\index"), "npm");
    write(&data.join(r"pnpm-cache\v11\meta.json"), "pnpm");
    write(&data.join(r"uv-cache\CACHEDIR.TAG"), "uv");
    write(&tmp.join("php_errors.log"), "old errors");
    // The new exe already started the window log in data\logs.
    write(&tmp.join("workbench-window.log"), "1 open_ms=1");
    write(&l.window_log(), "2 open_ms=2");
    write(&tmp.join("sess_abc"), "session");
    write(&tmp.join("sf_proc_00.out"), "");
    write(&tmp.join("other.txt"), "not PHP's");
    let node = fake_node_install(l, "24.22.3", &[]);
    let old_cache = data.join("npm-cache");
    write(
        &node::npmrc_path(&node),
        &format!(
            "registry=https://r.example/\r\ncache={}\r\n",
            old_cache.display()
        ),
    );
    let user = e.k.user();
    e.k.set_user_value(
        "pnpm_config_cache_dir",
        &data.join("pnpm-cache").to_string_lossy(),
        ValueKind::ExpandSz,
    );
    e.k.set_user_value("pnpm_config_state_dir", r"C:\mine", ValueKind::Sz);

    let plan = plan(l, &user, &e.tools(), &e.php, false).unwrap();
    let p = &plan.pending;
    assert!(p.conflicts.is_empty(), "{:?}", p.conflicts);
    assert_eq!(p.moves.len(), 5, "{:?}", p.moves);
    assert!(p.moves.contains(&Move {
        from: tmp.join("workbench-window.log"),
        to: l.logs_dir().join("workbench-window-from-tmp.log"),
    }));
    assert_eq!(
        p.temp_files,
        [tmp.join("sess_abc"), tmp.join("sf_proc_00.out")]
    );
    let vars: Vec<&str> = p.vars.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(vars, ["pnpm_config_cache_dir"], "another value is not ours");
    assert_eq!(p.npmrc.len(), 1);
    assert_eq!(p.profile.len(), 4);
    assert!(p.profile_kept.is_empty());
    let a = plan.apply_all.as_ref().unwrap();
    assert!(!a.save.is_noop());
    assert!(a.builds.iter().any(|b| !b.is_noop()), "the php.ini changes");

    let out = apply(l, &e.tools(), &e.php, &plan).unwrap();
    assert_eq!(out.moved.len(), 5);
    assert_eq!(out.temp_moved, 2);
    assert!(l.npm_cache().join(r"_cacache\index").is_file());
    assert!(l.pnpm_cache().join(r"v11\meta.json").is_file());
    assert!(l.uv_cache().join("CACHEDIR.TAG").is_file());
    assert!(!old_cache.exists());
    assert_eq!(fs::read_to_string(l.php_error_log()).unwrap(), "old errors");
    assert_eq!(fs::read_to_string(l.window_log()).unwrap(), "2 open_ms=2");
    assert!(l.php_tmp().join("sess_abc").is_file());
    assert!(tmp.join("other.txt").is_file(), "only the PHP temporaries");
    assert_eq!(
        e.var("pnpm_config_cache_dir").unwrap(),
        l.pnpm_cache().to_string_lossy()
    );
    let kind = env::read(&user, "pnpm_config_cache_dir")
        .unwrap()
        .unwrap()
        .kind;
    assert_eq!(kind, ValueKind::ExpandSz, "the kind found is kept");
    assert_eq!(e.var("pnpm_config_state_dir").unwrap(), r"C:\mine");
    let rc = fs::read_to_string(node::npmrc_path(&node)).unwrap();
    assert!(rc.contains("registry=https://r.example/"));
    assert!(rc.contains(&format!("cache={}", l.npm_cache().display())));
    assert_eq!(e.profile_path("sys_temp_dir"), "{root}/tmp/php");
    assert!(e.ini().contains("/data/logs/php_errors.log"));
    assert!(out.backup.join("moves.json").is_file());
    assert!(out.backup.join("environment.json").is_file());
    let again = pending(l, &user).unwrap();
    assert!(again.is_noop(), "{again:?}");

    // Undo from the backup folder.
    let u = plan_undo(l, &user, &out.backup, &e.tools(), &e.php, false).unwrap();
    assert!(u.skipped.is_empty(), "{:?}", u.skipped);
    assert_eq!(u.moves.len(), 7);
    apply_undo(l, &e.tools(), &e.php, &u).unwrap();
    assert!(old_cache.join(r"_cacache\index").is_file());
    assert!(!l.npm_cache().exists());
    assert!(tmp.join("sess_abc").is_file());
    assert_eq!(
        fs::read_to_string(tmp.join("workbench-window.log")).unwrap(),
        "1 open_ms=1"
    );
    assert_eq!(
        e.var("pnpm_config_cache_dir").unwrap(),
        data.join("pnpm-cache").to_string_lossy()
    );
    assert!(
        fs::read_to_string(node::npmrc_path(&node))
            .unwrap()
            .contains(&format!("cache={}", old_cache.display()))
    );
    assert_eq!(e.profile_path("sys_temp_dir"), "{root}/tmp");
    assert!(e.ini().contains("/tmp/php_errors.log"));
    drop(e.t);
}

#[test]
fn a_path_changed_by_hand_stays_and_a_conflict_refuses() {
    let e = old_root("lm-custom", Some(("sys_temp_dir", "C:/mytemp")));
    let l = &e.l;
    let user = e.k.user();
    write(&l.data_dir().join(r"npm-cache\a"), "old");
    write(&l.data_dir().join(r"pip-cache\b"), "old");
    write(&l.npm_cache().join("c"), "new");

    let plan = plan(l, &user, &e.tools(), &e.php, false).unwrap();
    let p = &plan.pending;
    let kept: Vec<&str> = p.profile_kept.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(kept, ["sys_temp_dir"]);
    assert_eq!(p.profile.len(), 3);
    assert_eq!(p.conflicts.len(), 1);
    assert_eq!(p.conflicts[0].to, l.npm_cache());

    // Refused before anything moves or is backed up.
    let err = apply(l, &e.tools(), &e.php, &plan).unwrap_err();
    assert!(err.to_string().contains("exists already"), "{err}");
    assert!(l.data_dir().join(r"pip-cache\b").is_file());
    assert!(!l.backup_dir().exists() || fs::read_dir(l.backup_dir()).unwrap().count() == 0);

    // Without the conflict, the hand-made value survives the migration.
    fs::rename(l.npm_cache(), e.t.path.join("aside")).unwrap();
    let plan = super::plan(l, &user, &e.tools(), &e.php, false).unwrap();
    apply(l, &e.tools(), &e.php, &plan).unwrap();
    assert_eq!(e.profile_path("sys_temp_dir"), "C:/mytemp");
    assert_eq!(e.profile_path("upload_tmp_dir"), "{root}/tmp/php");
    assert!(l.pip_cache().join("b").is_file());
}
