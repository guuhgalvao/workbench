//! The safety rules of the Cleanup, each on a fake root in `%TEMP%`.

use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;
use crate::install::download::{FolderTrash, NoProgress};
use crate::platform::exec::Output;
use crate::testing::TestDir;

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn junction(link: &Path, target: &Path) {
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    junction::create(target, link).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn git_init(dir: &Path) {
    git(dir, &["init", "-q"]);
    git(dir, &["config", "user.email", "test@example.invalid"]);
    git(dir, &["config", "user.name", "test"]);
    git(dir, &["config", "core.autocrlf", "false"]);
}

fn commit_all(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "test"]);
}

struct NoRun;
impl Runner for NoRun {
    fn run(&self, exe: &Path, _: &[String], _: &[(String, String)]) -> Result<Output> {
        panic!("unexpected run of {}", exe.display())
    }
    fn file_version(&self, _: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }
}

fn scan_all(l: &Layout) -> Scan {
    scan(
        l,
        &ScanOptions {
            window_open: Some(false),
            ..ScanOptions::default()
        },
        &NoProgress,
    )
    .unwrap()
}

fn find<'a>(s: &'a Scan, kind: &str, label: &str) -> Option<&'a Item> {
    s.items
        .iter()
        .find(|i| i.kind == kind && i.label.eq_ignore_ascii_case(label) && true)
}

fn find_in<'a>(s: &'a Scan, project: &str, kind: &str, label: &str) -> Option<&'a Item> {
    s.items.iter().find(|i| {
        i.kind == kind
            && i.label.eq_ignore_ascii_case(label)
            && i.project
                .as_ref()
                .is_some_and(|p| p.file_name().unwrap().to_string_lossy() == project)
    })
}

/// A root with the projects of the acceptance scenario.
fn scenario(t: &TestDir) -> (Layout, PathBuf) {
    let l = t.layout();
    let www = l.www_dir();
    let apps = l.root.join("apps");
    let outside = t.path.join("outside");
    write(&outside.join("keep.txt"), "outside");

    // pnpm, with a junction to a folder outside and a broken junction.
    let p = apps.join("pnpm-app");
    write(&p.join("package.json"), "{}");
    write(&p.join("pnpm-lock.yaml"), "lockfileVersion: 9");
    write(
        &p.join(r"node_modules\.pnpm\a@1\node_modules\a\index.js"),
        "a",
    );
    junction(&p.join(r"node_modules\linked"), &outside);
    let gone = t.path.join("gone");
    fs::create_dir_all(&gone).unwrap();
    junction(&p.join(r"node_modules\broken"), &gone);
    fs::remove_dir(&gone).unwrap();
    write(&p.join(r".next\cache\x.bin"), "next");
    write(&p.join(r"dist\app.js"), "tracked dist");
    write(&p.join(".gitignore"), "node_modules/\n.next/\n");
    git_init(&p);
    commit_all(&p);

    // npm and yarn.
    let n = apps.join("npm-app");
    write(&n.join("package.json"), "{}");
    write(&n.join("package-lock.json"), "{}");
    write(&n.join(r"node_modules\b\index.js"), "b");
    let y = apps.join("yarn-app");
    write(&y.join("package.json"), "{}");
    write(&y.join("yarn.lock"), "# yarn");
    write(&y.join(r"node_modules\c\index.js"), "c");
    // Without a lockfile.
    let nl = apps.join("nolock-app");
    write(&nl.join("package.json"), "{}");
    write(&nl.join(r"node_modules\d\index.js"), "d");

    // Composer, with the vendor of a theme (no composer.json beside it) and
    // a tracked vendor.
    let c = www.join("laravel-site");
    write(&c.join("composer.json"), "{}");
    write(&c.join("composer.lock"), "{}");
    write(&c.join("artisan"), "<?php");
    write(&c.join(r"vendor\autoload.php"), "<?php");
    write(&c.join(r"public\vendor\theme.css"), "css");
    write(
        &c.join(r"storage\framework\views\.gitignore"),
        "*\n!.gitignore\n",
    );
    write(
        &c.join(r"storage\framework\views\abc.php"),
        "<?php // compiled",
    );
    write(&c.join(r"storage\logs\.gitignore"), "*\n!.gitignore\n");
    write(&c.join(r"storage\logs\laravel.log"), "log");
    write(&c.join(".gitignore"), "/vendor\n");
    git_init(&c);
    commit_all(&c);
    let tv = www.join("tracked-vendor");
    write(&tv.join("composer.json"), "{}");
    write(&tv.join("composer.lock"), "{}");
    write(&tv.join(r"vendor\lib.php"), "<?php");
    git_init(&tv);
    commit_all(&tv);

    // The repository of the Workbench is left out by default.
    write(&apps.join(r"workbench\node_modules\e\index.js"), "e");
    write(&apps.join(r"workbench\package.json"), "{}");
    write(&apps.join(r"workbench\package-lock.json"), "{}");
    (l, outside)
}

#[test]
fn the_analysis_lists_what_the_rules_allow() {
    let t = TestDir::new("cleanup-scan");
    let (l, _) = scenario(&t);
    let s = scan_all(&l);

    let nm = find_in(&s, "pnpm-app", "node-modules", "node_modules").expect("pnpm node_modules");
    assert!(nm.marked);
    assert_eq!(nm.reinstall.as_deref(), Some("pnpm install"));
    assert_eq!(
        nm.size.links, 2,
        "the two junctions are counted, not entered"
    );
    assert_eq!(nm.size.files, 1, "the folder outside is not measured");
    assert!(find_in(&s, "pnpm-app", "build-output", ".next").is_some());
    assert!(
        find_in(&s, "pnpm-app", "build-output", "dist").is_none(),
        "a tracked dist stays out"
    );
    assert_eq!(
        find_in(&s, "npm-app", "node-modules", "node_modules")
            .unwrap()
            .reinstall
            .as_deref(),
        Some("npm ci")
    );
    assert_eq!(
        find_in(&s, "yarn-app", "node-modules", "node_modules")
            .unwrap()
            .reinstall
            .as_deref(),
        Some("yarn install")
    );
    // No git: the dependencies only, and without a lockfile not marked.
    let nl = find_in(&s, "nolock-app", "node-modules", "node_modules").unwrap();
    assert!(!nl.marked);
    assert_eq!(nl.note.as_ref().unwrap().code, "no-lockfile");

    let v = find_in(&s, "laravel-site", "vendor", "vendor").expect("vendor");
    assert_eq!(v.reinstall.as_deref(), Some("composer install"));
    assert!(
        find_in(&s, "laravel-site", "vendor", r"public\vendor").is_none(),
        "a vendor without composer.json beside it stays out"
    );
    assert!(
        find_in(&s, "tracked-vendor", "vendor", "vendor").is_none(),
        "a tracked vendor stays out"
    );
    let views = find_in(
        &s,
        "laravel-site",
        "laravel-views",
        r"storage\framework\views",
    )
    .unwrap();
    assert_eq!(views.paths().len(), 1, "the .gitignore stays");
    let logs = find_in(&s, "laravel-site", "laravel-logs", r"storage\logs").unwrap();
    assert!(!logs.marked);
    assert!(matches!(logs.removal, Removal::Trash));

    assert!(
        s.projects.iter().all(|p| p.name != "workbench"),
        "the repository of the Workbench is excluded"
    );
    assert!(find(&s, "node-modules", "node_modules").is_some());
}

#[test]
fn the_cleaning_removes_only_what_is_chosen_and_never_follows_links() {
    let t = TestDir::new("cleanup-run");
    let (l, outside) = scenario(&t);
    let s = scan_all(&l);
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    // A file in use in the npm project: that item stays, the rest goes.
    let locked = l.root.join(r"apps\npm-app\node_modules\b\index.js");
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&locked)
        .unwrap();
    let items = select(
        &s,
        &Selection {
            categories: vec![Category::Deps, Category::Build, Category::Laravel],
            ..Selection::default()
        },
    );
    let r = run(
        &l,
        &items,
        &RunTools {
            trash: &trash,
            runner: &NoRun,
            progress: &NoProgress,
        },
    );
    drop(lock);

    let by = |project: &str, kind: &str| {
        r.results
            .iter()
            .find(|x| {
                x.kind == kind
                    && x.project
                        .as_ref()
                        .is_some_and(|p| p.file_name().unwrap().to_string_lossy() == project)
            })
            .unwrap_or_else(|| panic!("{project} {kind}"))
    };
    let pnpm = l.root.join(r"apps\pnpm-app");
    assert_eq!(by("pnpm-app", "node-modules").outcome, Outcome::Removed);
    assert!(!pnpm.join("node_modules").exists());
    assert_eq!(
        fs::read_to_string(outside.join("keep.txt")).unwrap(),
        "outside",
        "the folder outside is intact"
    );
    assert!(!pnpm.join(".next").exists());
    assert!(pnpm.join(r"dist\app.js").exists(), "tracked: stays");

    let npm = by("npm-app", "node-modules");
    assert_eq!(npm.outcome, Outcome::Kept, "{npm:?}");
    assert!(npm.reason.as_ref().unwrap().contains("in use"), "{npm:?}");
    assert!(locked.exists(), "the item in use is intact");
    assert_eq!(by("yarn-app", "node-modules").outcome, Outcome::Removed);
    assert!(
        l.root.join(r"apps\nolock-app\node_modules").exists(),
        "without a lockfile, not marked: stays"
    );
    let site = l.root.join(r"www\laravel-site");
    assert!(!site.join("vendor").exists());
    assert!(site.join(r"public\vendor\theme.css").exists());
    assert!(site.join(r"storage\framework\views\.gitignore").exists());
    assert!(!site.join(r"storage\framework\views\abc.php").exists());
    assert!(
        site.join(r"storage\logs\laravel.log").exists(),
        "the logs are not marked by default"
    );
    assert!(l.root.join(r"www\tracked-vendor\vendor\lib.php").exists());
    assert!(l.root.join(r"apps\workbench\node_modules").exists());

    // Again, with the file closed: the npm item goes now.
    let s2 = scan_all(&l);
    let ids = vec![
        find_in(&s2, "npm-app", "node-modules", "node_modules")
            .unwrap()
            .id
            .clone(),
    ];
    let items = select(
        &s2,
        &Selection {
            ids,
            ..Selection::default()
        },
    );
    let r = run(
        &l,
        &items,
        &RunTools {
            trash: &trash,
            runner: &NoRun,
            progress: &NoProgress,
        },
    );
    assert_eq!(r.results[0].outcome, Outcome::Removed, "{:?}", r.results[0]);
}

#[test]
fn a_broken_junction_loses_only_the_link() {
    let t = TestDir::new("cleanup-broken");
    let dir = t.path.join("app\\node_modules");
    let target = t.path.join("target");
    fs::create_dir_all(&target).unwrap();
    junction(&dir.join("x"), &target);
    fs::remove_dir(&target).unwrap();
    // A junction to a live folder next to it.
    let live = t.path.join("live");
    write(&live.join("f.txt"), "live");
    junction(&dir.join("y"), &live);
    remove::remove(&dir).unwrap();
    assert!(!dir.exists());
    assert_eq!(fs::read_to_string(live.join("f.txt")).unwrap(), "live");
}

#[test]
fn a_link_given_as_the_item_is_removed_as_a_link() {
    let t = TestDir::new("cleanup-link-item");
    let live = t.path.join("live");
    write(&live.join("f.txt"), "live");
    let link = t.path.join("node_modules");
    junction(&link, &live);
    assert_eq!(walk::measure(&link, true, &|| false).links, 1);
    remove::remove(&link).unwrap();
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(live.join("f.txt").exists());
}

#[test]
fn long_paths_are_removed() {
    let t = TestDir::new("cleanup-long");
    let mut deep = t.path.join("node_modules");
    while deep.to_string_lossy().len() < 400 {
        deep = deep.join("a-rather-long-folder-name-0123456789");
    }
    let file = deep.join("index.js");
    fs::create_dir_all(winapi::verbatim(&deep)).unwrap();
    fs::write(winapi::verbatim(&file), "x").unwrap();
    let ro = winapi::verbatim(&deep.join("readonly.txt"));
    fs::write(&ro, "r").unwrap();
    let mut perms = fs::metadata(&ro).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&ro, perms).unwrap();
    let m = walk::measure(&t.path.join("node_modules"), true, &|| false);
    assert_eq!(m.files, 2);
    remove::remove(&t.path.join("node_modules")).unwrap();
    assert!(!t.path.join("node_modules").exists());
}

#[test]
fn hard_links_inside_count_as_freed_and_outside_do_not() {
    let t = TestDir::new("cleanup-links");
    let store = t.path.join("store");
    write(&store.join("pkg.js"), "0123456789");
    let nm = t.path.join("node_modules");
    fs::create_dir_all(&nm).unwrap();
    fs::hard_link(store.join("pkg.js"), nm.join("pkg.js")).unwrap();
    write(&nm.join("own.js"), "abc");
    let m = walk::measure(&nm, true, &|| false);
    assert_eq!(m.bytes, 13);
    assert_eq!(m.freeable, 3, "the linked file is kept by the store");
    // Both links inside: freed.
    let m = walk::measure(&t.path, true, &|| false);
    assert_eq!(m.freeable, 13);
    // Without counting links, the apparent size.
    assert_eq!(walk::measure(&nm, false, &|| false).freeable, 13);
}

#[test]
fn an_open_folder_is_left_intact() {
    let t = TestDir::new("cleanup-open");
    let dir = t.path.join("node_modules");
    write(&dir.join(r"a\b.js"), "b");
    write(&dir.join(r"c\d.js"), "d");
    let f = fs::OpenOptions::new()
        .read(true)
        .open(dir.join(r"c\d.js"))
        .unwrap();
    let err = remove::remove(&dir).unwrap_err();
    assert!(matches!(err, remove::Failure::InUse(_)), "{err:?}");
    assert!(dir.join(r"a\b.js").exists(), "nothing was touched");
    drop(f);
    remove::remove(&dir).unwrap();
    assert!(!dir.exists());
}

#[test]
fn an_interrupted_removal_is_listed_and_finished() {
    let t = TestDir::new("cleanup-interrupted");
    let l = t.layout();
    let p = l.root.join(r"apps\app");
    write(&p.join("package.json"), "{}");
    let left = p.join(format!("node_modules{}20261128-120000", remove::REMOVING));
    write(&left.join("x.js"), "x");
    let s = scan_all(&l);
    let i = s
        .items
        .iter()
        .find(|i| i.kind == "interrupted")
        .expect("listed");
    assert_eq!(i.category, Category::Deps);
    let r = run(
        &l,
        &[i],
        &RunTools {
            trash: &FolderTrash {
                dir: t.path.join("trash"),
            },
            runner: &NoRun,
            progress: &NoProgress,
        },
    );
    assert_eq!(r.results[0].outcome, Outcome::Removed);
    assert!(!left.exists());
}

#[test]
fn caches_temporaries_backups_and_leftovers() {
    let t = TestDir::new("cleanup-workbench");
    let l = t.layout();
    let d = l.downloads_dir();
    write(&l.manifest_path(), "{}");
    write(&d.join(r"php\php-8.4.28-nts-Win32-vs17-x64.zip"), "zip");
    write(&d.join(r"php\php-8.3.1-nts-Win32-vs16-x64.zip"), "old");
    write(
        &d.join(r"php\php-8.3.2-nts-Win32-vs16-x64.zip.part"),
        "part",
    );
    write(&d.join(r"catalog\releases.json"), "{}");
    fs::create_dir_all(l.php_dir().join("php-8.4.28-nts-Win32-vs17-x64")).unwrap();
    write(&l.npm_cache().join(r"_cacache\index"), "npm");
    write(&l.pnpm_cache().join(r"v11\meta.json"), "pnpm");
    write(&l.composer_home().join(r"cache\files\a.zip"), "composer");
    write(&l.tmp_dir().join("php_errors.log"), "errors");
    write(&l.logs_dir().join("mysql.log"), "current");
    write(&l.logs_dir().join("mysql.1.log"), "rotated");
    write(&l.logs_dir().join("php-8.4.log"), "current");
    write(
        &l.logs_dir().join(r"nginx\access-20261101-101010.log"),
        "old",
    );
    for ts in ["20261001-100000", "20261002-100000", "20261003-100000"] {
        write(&l.backup_dir().join(format!("{ts}-nginx\\a.conf")), "x");
    }
    write(&l.backup_dir().join(r"20261003-100000-dns\rule.reg"), "x");
    // Phase 12: the backups of PostgreSQL (three plain ones, the middle one
    // goes) and one migration folder (the only one of its kind: it stays),
    // its rotated log, and the cluster, never listed.
    for ts in ["20261001-100000", "20261002-100000", "20261003-100000"] {
        write(
            &l.backup_dir().join(format!(r"postgresql\{ts}\shop.dump")),
            "x",
        );
    }
    write(
        &l.backup_dir()
            .join(r"postgresql\20261001-090000-migrate\globals.sql"),
        "x",
    );
    write(&l.logs_dir().join("postgresql.1.log"), "rotated");
    write(&l.postgres_data_dir(18).join("PG_VERSION"), "18\n");
    write(&l.postgres_data_dir(18).join(r"base\1\1259"), "x");
    write(
        &d.join(r"postgresql\postgresql-18.5-1-windows-x64-binaries.zip"),
        "old",
    );
    write(
        &d.join(r"postgresql\postgresql-18.7-2-windows-x64-binaries.zip"),
        "zip",
    );
    fs::create_dir_all(l.postgres_dir().join("postgresql-18.7-windows-x64")).unwrap();
    write(&d.join(r"postgis\postgis-bundle-pg18-3.7.0x64.zip"), "zip");
    write(&l.ssl_sites_dir().join("gone.crt"), "c");
    write(&l.ssl_sites_dir().join("gone.key"), "k");
    write(&l.ssl_sites_dir().join("_default.crt"), "c");
    write(&l.composer_home().join("composer-old.phar"), "old");
    write(&l.composer_home().join("composer.phar"), "keep");
    let s = scan_all(&l);

    let old = find(&s, "downloads-old", r"data\downloads (downloads-old)").unwrap();
    let mut olds: Vec<String> = old
        .paths()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    olds.sort();
    assert_eq!(
        olds,
        [
            "php-8.3.1-nts-Win32-vs16-x64.zip",
            "postgresql-18.5-1-windows-x64-binaries.zip"
        ],
        "the zip of 18.7 is installed; the PostGIS bundle stays"
    );
    let reused = find(&s, "downloads-reused", r"data\downloads (downloads-reused)").unwrap();
    assert!(!reused.marked);
    assert_eq!(reused.paths().len(), 1, "the PostGIS bundle");
    assert!(
        s.items
            .iter()
            .flat_map(|i| i.paths())
            .all(|p| !p.starts_with(l.data_dir().join("postgresql"))),
        "data\\postgresql is never listed"
    );
    let inst = find(
        &s,
        "downloads-installed",
        r"data\downloads (downloads-installed)",
    )
    .unwrap();
    assert!(inst.marked);
    assert_eq!(inst.paths().len(), 2, "PHP 8.4.28 and PostgreSQL 18.7");
    assert!(
        find(
            &s,
            "downloads-partial",
            r"data\downloads (downloads-partial)"
        )
        .is_some()
    );
    assert!(
        s.items
            .iter()
            .flat_map(|i| i.paths())
            .all(|p| !p.ends_with("manifest.json")),
        "the manifest stays"
    );
    assert!(s.items.iter().any(|i| i.kind == "pnpm-cache"));
    // No node nor php in this root: the caches go by deletion.
    let npm = s.items.iter().find(|i| i.kind == "npm-cache").unwrap();
    assert!(matches!(npm.removal, Removal::Permanent));
    let logs = s.items.iter().find(|i| i.kind == "old-logs").unwrap();
    let names: Vec<String> = logs
        .paths()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.contains(&"mysql.1.log".to_string()));
    assert!(names.contains(&"postgresql.1.log".to_string()));
    let b = s.items.iter().find(|i| i.kind == "backups").unwrap();
    // nginx: the oldest and the newest stay; dns: the only one stays;
    // postgresql: the middle one goes, the migration stays.
    assert_eq!(b.paths().len(), 2, "{:?}", b.paths());
    assert!(
        b.paths()
            .iter()
            .any(|p| p.ends_with("20261002-100000-nginx"))
    );
    assert!(
        b.paths()
            .iter()
            .any(|p| p.ends_with(r"postgresql\20261002-100000"))
    );
    let phars = s
        .items
        .iter()
        .find(|i| i.kind == "composer-old-phar")
        .unwrap();
    assert_eq!(phars.paths().len(), 1, "only the *-old.phar");
    assert!(!phars.marked);
    assert!(matches!(phars.removal, Removal::Trash));
    let ssl = s.items.iter().find(|i| i.kind == "ssl-site").unwrap();
    assert_eq!(ssl.paths().len(), 2);
    assert!(!ssl.marked);
    assert!(matches!(ssl.removal, Removal::Trash));

    // The marked ones go; the Trash items to the (fake) Recycle Bin.
    let items = select(&s, &Selection::default());
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let r = run(
        &l,
        &items,
        &RunTools {
            trash: &trash,
            runner: &NoRun,
            progress: &NoProgress,
        },
    );
    assert!(
        r.results.iter().all(|x| x.outcome == Outcome::Removed),
        "{r:?}"
    );
    assert!(l.manifest_path().exists());
    // The package of an installed version goes too; what is read again stays.
    assert!(!d.join(r"php\php-8.4.28-nts-Win32-vs17-x64.zip").exists());
    assert!(d.join(r"postgis\postgis-bundle-pg18-3.7.0x64.zip").exists());
    assert!(!d.join(r"php\php-8.3.1-nts-Win32-vs16-x64.zip").exists());
    assert!(t.path.join(r"trash\20261002-100000-nginx").exists());
    assert!(l.backup_dir().join("20261001-100000-nginx").exists());
    assert!(l.backup_dir().join("20261003-100000-nginx").exists());
    assert!(l.logs_dir().join("mysql.log").exists());
    assert!(l.logs_dir().join("php-8.4.log").exists());
    assert!(l.ssl_sites_dir().join("gone.crt").exists(), "not marked");
    assert!(l.tmp_dir().join("php_errors.log").exists(), "not marked");
}

#[test]
fn php_temporaries_in_tmp_php_and_in_the_old_place() {
    let t = TestDir::new("cleanup-phptmp");
    let l = t.layout();
    let two_days_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
    let old = |p: &Path| {
        write(p, "x");
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(two_days_ago)
            .unwrap();
    };
    old(&l.php_tmp().join("sf_proc_00.out"));
    old(&l.php_tmp().join("sess_abc"));
    old(&l.tmp_dir().join("sf_proc_01.err"));
    write(&l.php_tmp().join("sf_proc_02.out"), "recent");
    write(&l.tmp_dir().join("workbench-window.log"), "x");
    write(&l.php_error_log(), "errors");
    let s = scan_all(&l);

    let files = s.items.iter().find(|i| i.kind == "tmp-files").unwrap();
    let mut names: Vec<String> = files
        .paths()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["sf_proc_00.out", "sf_proc_01.err"]);
    let sessions = s.items.iter().find(|i| i.kind == "php-sessions").unwrap();
    assert_eq!(sessions.paths(), [l.php_tmp().join("sess_abc")]);
    // tmp\php itself and the old window log are not "other".
    assert!(!s.items.iter().any(|i| i.kind == "tmp-other"));
    let log = find(&s, "php-error-log", r"data\logs\php_errors.log").unwrap();
    assert!(!log.marked);
}

#[test]
fn the_window_and_the_installs_block_their_items() {
    let t = TestDir::new("cleanup-blocked");
    let l = t.layout();
    write(
        &l.webview_dir().join(r"EBWebView\Default\Cache\data_0"),
        "c",
    );
    write(&l.downloads_dir().join(r"php\x.zip.part"), "p");
    let s = scan(
        &l,
        &ScanOptions {
            window_open: Some(true),
            downloads_busy: true,
            ..ScanOptions::default()
        },
        &NoProgress,
    )
    .unwrap();
    let w = s.items.iter().find(|i| i.kind == "webview-cache").unwrap();
    assert_eq!(w.blocked.as_ref().unwrap().code, "window-open");
    let p = s
        .items
        .iter()
        .find(|i| i.kind == "downloads-partial")
        .unwrap();
    assert!(p.blocked.is_some());
    assert!(
        select(&s, &Selection::default())
            .iter()
            .all(|i| i.blocked.is_none())
    );
}

/// Records the commands and empties `_cacache` like `npm cache clean`.
/// A recorded call: the program, its arguments and its environment.
type Call = (PathBuf, Vec<String>, Vec<(String, String)>);
struct FakeNpm(std::sync::Mutex<Vec<Call>>);
impl Runner for FakeNpm {
    fn run(&self, exe: &Path, args: &[String], env: &[(String, String)]) -> Result<Output> {
        self.0
            .lock()
            .unwrap()
            .push((exe.to_path_buf(), args.to_vec(), env.to_vec()));
        if let Some((_, cache)) = env.iter().find(|(k, _)| k == "npm_config_cache") {
            fs::remove_dir_all(Path::new(cache).join("_cacache")).unwrap();
        }
        Ok(Output::default())
    }
    fn file_version(&self, _: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }
}

#[test]
fn the_package_managers_run_with_the_workbench_environment() {
    let t = TestDir::new("cleanup-commands");
    let l = t.layout();
    write(&l.node_current_link().join("node.exe"), "");
    write(
        &l.node_current_link()
            .join(r"node_modules\npm\bin\npm-cli.js"),
        "",
    );
    write(&l.pnpm_current_link().join("pnpm.exe"), "");
    write(&l.pnpm_home().join(r"store\v11\files\00\abc"), "pkg");
    write(&l.pnpm_home().join(r"store\v11\index.db"), "index");
    write(&l.npm_cache().join(r"_cacache\content\x"), "0123456789");
    write(&l.npm_cache().join(r"_npx\y"), "npx");
    let s = scan(
        &l,
        &ScanOptions {
            categories: vec![Category::Npm, Category::Pnpm],
            window_open: Some(false),
            ..ScanOptions::default()
        },
        &NoProgress,
    )
    .unwrap();
    let npm = s.items.iter().find(|i| i.kind == "npm-cache").unwrap();
    assert_eq!(npm.size.freeable, 10, "only _cacache goes");
    assert!(matches!(npm.removal, Removal::Command { .. }));
    let store = s.items.iter().find(|i| i.kind == "pnpm-store").unwrap();
    assert!(store.links);
    assert_eq!(
        store.size.freeable, 3,
        "only the package files, not index.db"
    );
    assert_eq!(store.size.bytes, 3 + 5);
    let runner = FakeNpm(std::sync::Mutex::new(Vec::new()));
    let r = run(
        &l,
        &[npm, store],
        &RunTools {
            trash: &FolderTrash {
                dir: t.path.join("trash"),
            },
            runner: &runner,
            progress: &NoProgress,
        },
    );
    assert_eq!(r.results[0].outcome, Outcome::Removed);
    assert_eq!(r.results[0].measured, Some(10));
    let calls = runner.0.lock().unwrap();
    assert_eq!(calls[0].1[1..4], ["cache", "clean", "--force"]);
    assert_eq!(
        calls[0].1[4..],
        [
            "--cache".to_string(),
            l.npm_cache().to_string_lossy().into_owned()
        ],
        "the cache folder is on the command line"
    );
    assert_eq!(calls[1].1[..3], ["store", "prune", "--store-dir"]);
    assert_eq!(
        calls[1].1[3],
        l.pnpm_home().join("store").to_string_lossy(),
        "exactly the store of this root"
    );
    assert!(calls[1].2.iter().any(|(k, _)| k == "PNPM_HOME"));
    assert!(l.npm_cache().join(r"_npx\y").exists());
}

#[test]
fn python_venvs_pycache_and_the_caches_of_pip_and_uv() {
    let t = TestDir::new("cleanup-python");
    let l = t.layout();
    let apps = l.root.join("apps");
    // uv, with a venv and bytecode (one inside the venv: it goes with it).
    let a = apps.join("uv-app");
    write(&a.join("pyproject.toml"), "[project]\nname = \"a\"\n");
    write(&a.join("uv.lock"), "version = 1");
    write(&a.join(r".venv\pyvenv.cfg"), "home = C:\\x\n");
    write(
        &a.join(r".venv\Lib\site-packages\m\__pycache__\m.pyc"),
        "pyc",
    );
    write(&a.join(r"src\app\__pycache__\a.cpython-313.pyc"), "pyc");
    write(&a.join(r"tests\__pycache__\t.cpython-313.pyc"), "pyc");
    // Nothing says what the venv had: listed, not marked.
    let b = apps.join("loose");
    write(&b.join(r"venv\pyvenv.cfg"), "home = C:\\x\n");
    write(&b.join("main.py"), "print()");
    // The caches, with the programs.
    write(&l.python_current_link().join("python.exe"), "");
    write(&l.uv_current_link().join("uv.exe"), "");
    write(&l.pip_cache().join(r"http-v2\x"), "0123");
    write(&l.uv_cache().join(r"archive-v0\y"), "01234567");
    let s = scan_all(&l);

    let venv = find_in(&s, "uv-app", "venv", ".venv").expect("the venv");
    assert_eq!(venv.category, Category::Deps);
    assert_eq!(venv.reinstall.as_deref(), Some("uv sync"));
    assert!(venv.marked);
    let py = find_in(&s, "uv-app", "pycache", "__pycache__").expect("the bytecode");
    assert_eq!(py.category, Category::Build);
    match &py.target {
        Target::Entries { paths } => assert_eq!(paths.len(), 2, "not the one in the venv"),
        other => panic!("{other:?}"),
    }
    let loose = find_in(&s, "loose", "venv", "venv").unwrap();
    assert!(!loose.marked);

    let pip = s.items.iter().find(|i| i.kind == "pip-cache").unwrap();
    assert_eq!(pip.category, Category::Python);
    let uv = s.items.iter().find(|i| i.kind == "uv-cache").unwrap();
    assert!(uv.links);
    let runner = FakeNpm(std::sync::Mutex::new(Vec::new()));
    let r = run(
        &l,
        &[pip, uv, py],
        &RunTools {
            trash: &FolderTrash {
                dir: t.path.join("trash"),
            },
            runner: &runner,
            progress: &NoProgress,
        },
    );
    assert!(
        r.results.iter().all(|x| x.outcome == Outcome::Removed),
        "{r:?}"
    );
    let calls = runner.0.lock().unwrap();
    assert_eq!(calls[0].1[..5], ["-I", "-m", "pip", "cache", "purge"]);
    assert_eq!(calls[0].1[6], l.pip_cache().to_string_lossy());
    assert_eq!(calls[1].1[..3], ["cache", "clean", "--cache-dir"]);
    assert_eq!(calls[1].1[3], l.uv_cache().to_string_lossy());
    assert!(!a.join(r"src\app\__pycache__").exists());
    assert!(a.join(r"src\app").is_dir());
    assert!(a.join(r".venv\Lib\site-packages\m\__pycache__").exists());
    assert_eq!(Category::parse("python"), Some(Category::Python));
}

#[test]
fn a_loaded_program_file_keeps_its_folder() {
    // This test runs from target\debug\deps: its own exe is a loaded module.
    let exe = std::env::current_exe().unwrap();
    let modules = winproc::loaded_modules();
    let dir = exe.parent().unwrap();
    let who = remove::loaded_under(&modules, dir).expect("the test exe is loaded");
    assert!(
        who.contains(&format!("pid {}", std::process::id())),
        "{who}"
    );
    assert!(remove::loaded_under(&modules, Path::new(r"C:\no\such\folder")).is_none());
    assert!(remove::is_inside(
        Path::new(r"C:\A\b\c.node"),
        Path::new(r"c:\a\B")
    ));
    assert!(!remove::is_inside(
        Path::new(r"C:\A\bc"),
        Path::new(r"C:\a\b")
    ));
    assert!(remove::is_inside(
        Path::new(r"\\?\C:\a\b"),
        Path::new(r"C:\a")
    ));
}

#[test]
fn categories_parse_and_settings_default() {
    assert_eq!(Category::parse("webview2"), Some(Category::Webview));
    assert_eq!(Category::parse("DEPS"), Some(Category::Deps));
    assert_eq!(Category::parse("x"), None);
    let c = appsettings::Cleanup::default();
    let l = Layout::new(r"C:\wb");
    assert_eq!(c.excluded(&l), vec![PathBuf::from(r"C:\wb\apps\workbench")]);
}

#[test]
fn the_old_composer_phars_alone_go_to_the_trash() {
    let t = TestDir::new("cleanup-old-phar");
    let l = t.layout();
    let home = l.composer_home();
    write(&home.join("composer-old.phar"), "old-bytes");
    write(&home.join("composer.phar"), "keep");
    write(&home.join("auth.json"), "{}");
    write(&home.join(r"cache\files\a.zip"), "cache");
    write(&home.join(r"vendor\laravel\installer\x.php"), "<?php");
    let s = scan_all(&l);
    let item = s
        .items
        .iter()
        .find(|i| i.kind == "composer-old-phar")
        .unwrap();
    assert_eq!(item.paths(), [home.join("composer-old.phar")]);
    assert_eq!(item.size.bytes, "old-bytes".len() as u64, "not the folder");
    assert!(!item.marked && matches!(item.removal, Removal::Trash));

    let sel = Selection {
        ids: vec![item.id.clone()],
        ..Selection::default()
    };
    let items = select(&s, &sel);
    assert_eq!(items.len(), 1);
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let r = run(
        &l,
        &items,
        &RunTools {
            trash: &trash,
            runner: &NoRun,
            progress: &NoProgress,
        },
    );
    assert!(
        r.results.iter().all(|x| x.outcome == Outcome::Removed),
        "{r:?}"
    );
    assert!(!home.join("composer-old.phar").exists());
    assert!(t.path.join(r"trash\composer-old.phar").exists());
    for kept in [
        "composer.phar",
        "auth.json",
        r"cache\files\a.zip",
        r"vendor\laravel\installer\x.php",
    ] {
        assert!(home.join(kept).exists(), "{kept} stays");
    }
}

#[test]
fn the_caches_of_yarn_go_for_good() {
    let t = TestDir::new("cleanup-yarn");
    let l = t.layout();
    write(&l.yarn_cache().join(r"v6\npm-left-pad\index.js"), "0123");
    write(
        &l.yarn_berry().join(r"cache\left-pad-npm-1.3.0.zip"),
        "01234567",
    );
    // The zero-install cache of a project is never a cache item.
    let p = l.root.join(r"apps\berry");
    write(
        &p.join("package.json"),
        r#"{"packageManager":"yarn@4.19.0"}"#,
    );
    write(&p.join("yarn.lock"), "__metadata:\n");
    write(&p.join(r".yarn\cache\left-pad-npm-1.3.0.zip"), "01234567");
    let s = scan_all(&l);
    let items: Vec<&Item> = s
        .items
        .iter()
        .filter(|i| i.category == Category::Yarn)
        .collect();
    let kinds: Vec<&str> = items.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(kinds, ["yarn-cache", "yarn-berry-cache"]);
    assert!(
        items
            .iter()
            .all(|i| matches!(i.removal, Removal::Permanent))
    );
    let r = run(
        &l,
        &items,
        &RunTools {
            trash: &FolderTrash {
                dir: t.path.join("trash"),
            },
            runner: &crate::testing::FakeTool,
            progress: &NoProgress,
        },
    );
    assert!(
        r.results.iter().all(|x| x.outcome == Outcome::Removed),
        "{r:?}"
    );
    assert!(l.yarn_cache().is_dir(), "the folder stays");
    assert!(!l.yarn_cache().join("v6").exists());
    assert!(p.join(r".yarn\cache\left-pad-npm-1.3.0.zip").is_file());
    assert_eq!(Category::parse("yarn"), Some(Category::Yarn));
}

#[test]
fn the_reinstall_follows_the_order_of_the_lockfiles_with_yarn_before_npm() {
    let t = TestDir::new("cleanup-lock-order");
    let l = t.layout();
    let a = l.root.join(r"apps\both");
    write(&a.join("package.json"), r#"{"name":"both"}"#);
    write(&a.join("yarn.lock"), "# yarn");
    write(&a.join("package-lock.json"), "{}");
    write(&a.join(r"node_modules\x\index.js"), "0123");
    write(&a.join(".gitignore"), "node_modules/\n");
    git_init(&a);
    commit_all(&a);
    let s = scan_all(&l);
    let deps = find_in(&s, "both", "node-modules", "node_modules").expect("node_modules");
    assert_eq!(deps.reinstall.as_deref(), Some("yarn install"));
    assert!(deps.marked, "a lockfile is there");
}

/// Phase 20: the Gradle folders of an Expo app, inside an `android` that git
/// ignores (the one `expo prebuild` makes).
#[test]
fn the_android_build_folders_of_an_expo_app_are_build_outputs() {
    let t = TestDir::new("cleanup-android");
    let l = t.layout();
    let p = l.root.join("apps").join("expo-app");
    write(&p.join("package.json"), "{}");
    write(&p.join("package-lock.json"), "{}");
    write(&p.join(".gitignore"), "node_modules/\n/android\n");
    for rel in [
        "android/build",
        "android/app/build",
        "android/.gradle",
        "android/app/.cxx",
    ] {
        write(&p.join(rel).join("out.bin"), "0123");
    }
    write(&p.join("android/app/build.gradle"), "// kept");
    git_init(&p);
    commit_all(&p);
    let s = scan_all(&l);
    let found: Vec<String> = s
        .items
        .iter()
        .filter(|i| i.kind == "build-output")
        .map(|i| i.label.replace('\\', "/"))
        .collect();
    for want in [
        "android/build",
        "android/app/build",
        "android/.gradle",
        "android/app/.cxx",
    ] {
        assert!(found.iter().any(|f| f == want), "{want}: {found:?}");
    }
}

#[test]
fn no_selection_takes_the_sqlite_database_of_a_project() {
    let t = TestDir::new("cleanup-sqlite");
    let l = t.layout();
    let p = l.www_dir().join("lite");
    // Ignored by git, as Laravel does, beside things that do go.
    write(
        &p.join(".gitignore"),
        "*.sqlite\n*.db\nnode_modules\ndist\n",
    );
    write(&p.join("package.json"), "{}");
    write(&p.join("package-lock.json"), "{}");
    git_init(&p);
    commit_all(&p);
    let databases = [
        p.join(r"database\database.sqlite"),
        p.join("dev.db"),
        p.join("storage").join("app.sqlite"),
    ];
    for d in &databases {
        write(d, "SQLite format 3");
    }
    write(&p.join(r"node_modules\a\index.js"), "a");
    write(&p.join(r"dist\app.js"), "b");

    // Backups of two files: the middle one of each is old and goes.
    let backups = l.backup_dir().join("sqlite");
    for name in [
        "20200101-000000-lite~dev.db",
        "20200102-000000-lite~dev.db",
        "20200103-000000-lite~dev.db",
        "20200101-000000-lite~database+database.sqlite",
    ] {
        write(&backups.join(name).join("x"), "backup");
    }

    let s = scan_all(&l);
    let items = select(
        &s,
        &Selection {
            categories: vec![
                Category::Deps,
                Category::Build,
                Category::Laravel,
                Category::Temp,
                Category::Backups,
                Category::Leftovers,
            ],
            ..Selection::default()
        },
    );
    run(
        &l,
        &items,
        &RunTools {
            trash: &FolderTrash {
                dir: t.path.join("trash"),
            },
            runner: &NoRun,
            progress: &NoProgress,
        },
    );
    assert!(
        !p.join("node_modules").exists(),
        "the run did remove things"
    );
    for d in &databases {
        assert!(d.is_file(), "{}", d.display());
    }
    assert!(!backups.join("20200102-000000-lite~dev.db").exists());
    for kept in [
        "20200101-000000-lite~dev.db",
        "20200103-000000-lite~dev.db",
        "20200101-000000-lite~database+database.sqlite",
    ] {
        assert!(backups.join(kept).is_dir(), "{kept}");
    }
}

#[test]
fn an_update_of_workbench_under_way_is_not_a_leftover() {
    let t = TestDir::new("cleanup-selfupdate");
    let l = t.layout();
    let staging = l.staging_dir();
    write(&staging.join(r"self-update-0.24.0\Workbench.exe"), "new");
    write(&staging.join(r"node-v24.0.0-win-x64\node.exe"), "left");
    write(&crate::selfupdate::journal_path(&l), "{}");
    let paths = || {
        let s = scan_all(&l);
        let item = s.items.iter().find(|i| i.kind == "staging").unwrap();
        item.paths().len()
    };
    assert_eq!(paths(), 1);
    // Without the journal, the download is only a leftover.
    fs::remove_file(crate::selfupdate::journal_path(&l)).unwrap();
    assert_eq!(paths(), 2);
}
