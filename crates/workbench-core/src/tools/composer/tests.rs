use std::fs;

use super::*;
use crate::install::download::{DirFetcher, FolderTrash, Manifest, NoProgress, Tools, sha256_file};
use crate::platform::junction::{self, LinkState};
use crate::testing::{FakeTool, TestDir, fake_composer_server};
use crate::tools::{
    ToolInstaller, discover, install, load_catalog, plan_install, plan_update, use_version,
};

struct Env {
    _t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    let server = t.path.join("server");
    fake_composer_server(
        &server,
        &[("2.11.3", false), ("2.2.33", true)],
        &["2.10.3", "2.11.0"],
    );
    Env {
        fetcher: DirFetcher { dir: server },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        l,
        _t: t,
    }
}

impl Env {
    fn installer(&self) -> ToolInstaller<'_> {
        ToolInstaller {
            layout: &self.l,
            tools: Tools {
                fetcher: &self.fetcher,
                trash: &self.trash,
                progress: &NoProgress,
            },
            runner: &FakeTool,
        }
    }

    fn catalog(&self) -> ToolCatalog {
        load_catalog(&self.l, Tool::Composer, &self.fetcher, Refresh::Always).unwrap()
    }

    /// An active PHP: `php.exe` in `bin\php\current` (a plain folder is enough).
    fn with_php(&self) {
        let cur = self.l.current_link();
        fs::create_dir_all(&cur).unwrap();
        fs::write(cur.join("php.exe"), "php 8.4.28").unwrap();
    }

    /// The loose phar and launchers of before phase 18.
    fn legacy(&self, version: &str) {
        let d = self.l.composer_dir();
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("composer.phar"),
            format!("composer {version} (fake)"),
        )
        .unwrap();
        fs::write(
            d.join("composer.bat"),
            "@echo OFF\r\nphp \"%~dp0composer.phar\" %*\r\n",
        )
        .unwrap();
        fs::write(
            d.join("composer"),
            "#!/bin/sh\nphp \"${dir}/composer.phar\" \"$@\"\n",
        )
        .unwrap();
    }
}

const VERSIONS: &str = r#"{
 "stable": [
  {"path": "/download/2.11.3/composer.phar", "version": "2.11.3", "min-php": 70205, "lts": false, "maintenance": "bugfix", "maintenance-until": null},
  {"path": "/download/2.2.33/composer.phar", "version": "2.2.33", "min-php": 50302, "lts": true, "maintenance": "critical-security", "maintenance-until": "2026-12-31"}
 ],
 "preview": [
  {"path": "/download/2.12.0-RC1/composer.phar", "version": "2.12.0-RC1", "min-php": 70205, "lts": false},
  {"path": "/download/2.11.3/composer.phar", "version": "2.11.3", "min-php": 70205, "lts": false}
 ],
 "snapshot": [{"path": "/composer.phar", "version": "591c7d86109cb865ad91b57c470b07fcf3054824", "min-php": 70205, "lts": false}],
 "1": [{"path": "/download/1.10.28/composer.phar", "version": "1.10.28", "min-php": 50300, "lts": false, "eol": true}]
}"#;

#[test]
fn reads_the_channels_the_lts_and_the_php_each_needs() {
    let r = parse_releases(VERSIONS).unwrap();
    crate::testing::assert_package_owner(&r);
    // Stable and the LTS; the snapshot (a commit), the 1.x line and a
    // preview that is not x.y.z are left out.
    let v: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["2.11.3", "2.2.33"]);
    assert_eq!(r[0].min_php.as_deref(), Some("7.2.5"));
    assert_eq!(r[0].channel, Channel::Stable);
    assert_eq!(r[0].lts, None);
    assert_eq!(r[1].channel, Channel::Lts);
    assert_eq!(r[1].lts.as_deref(), Some("2.2"));
    assert_eq!(r[1].min_php.as_deref(), Some("5.3.2"));
    assert_eq!(r[1].until.as_deref(), Some("2026-12-31"));
    assert_eq!(r[0].name, "composer-2.11.3");
    assert_eq!(
        r[0].url,
        "https://getcomposer.org/download/2.11.3/composer.phar"
    );
    assert!(crate::install::download::check_url(&r[0].url).is_ok());
    assert!(crate::install::download::check_url(VERSIONS_URL).is_ok());
    assert!(crate::install::download::check_url(&sha256_url(&r[0].version)).is_ok());
    // Only the paths of the rule: not the rest of the site.
    assert!(crate::install::download::check_url("https://getcomposer.org/installer").is_err());
    assert_eq!(min_php_text(80100), "8.1.0");
    // By number: any 2.x; Composer 1 is gone.
    assert!(release_for("2.10.3").is_some());
    assert!(release_for("1.10.28").is_none());
    assert_eq!(Tool::Composer.line_of(&r[0].version), "2");
    assert_eq!(Tool::Composer.line_of(&r[1].version), "2.2");
}

#[test]
fn installs_with_the_published_checksum_and_runs_it() {
    let e = env("composer-install");
    e.with_php();
    let cat = e.catalog();
    let plan = plan_install(&e.l, &cat, "stable").unwrap();
    assert_eq!(plan.release.name, "composer-2.11.3");
    let out = install(&e.installer(), &plan).unwrap();
    assert_eq!(out.checksum_source, SOURCE);
    assert!(
        out.version_output.contains("Composer version 2.11.3"),
        "{}",
        out.version_output
    );
    assert_eq!(out.final_problem, None);
    assert!(out.dir.join("composer.phar").is_file());
    assert_eq!(
        plan.zip,
        e.l.downloads_dir().join(r"composer\2.11.3\composer.phar")
    );
    assert!(Manifest::load(&e.l).unwrap().get(&e.l, &plan.zip).is_some());
    // Not in the PATH by itself, and not active until it is chosen.
    assert_eq!(Tool::Composer.path_entry(&e.l), None);
    assert_eq!(standing(&e.l).unwrap(), Standing::NoCurrent);
    // The same version again is refused; the LTS is another folder.
    assert!(matches!(
        plan_install(&e.l, &cat, "2.11.3"),
        Err(Error::AlreadyInstalled { .. })
    ));
    assert_eq!(
        plan_install(&e.l, &cat, "lts").unwrap().release.name,
        "composer-2.2.33"
    );
}

#[test]
fn installs_a_version_the_list_does_not_have() {
    let e = env("composer-unlisted");
    e.with_php();
    let cat = e.catalog();
    let plan = plan_install(&e.l, &cat, "2.10.3").unwrap();
    assert_eq!(plan.release.name, "composer-2.10.3");
    install(&e.installer(), &plan).unwrap();
    // A version the site does not serve ends in a network error, not in a folder.
    let p = plan_install(&e.l, &cat, "2.9.9").unwrap();
    assert!(install(&e.installer(), &p).is_err());
    assert!(!Tool::Composer.dir(&e.l).join("composer-2.9.9").exists());
    // Something that is not a version stays "not in the catalog".
    assert!(matches!(
        plan_install(&e.l, &cat, "banana"),
        Err(Error::NotInCatalog { .. })
    ));
}

#[test]
fn a_phar_that_is_not_the_published_one_is_refused() {
    let e = env("composer-bad-hash");
    e.with_php();
    let cat = e.catalog();
    fs::write(
        e.fetcher.dir.join(r"download\2.11.3\composer.phar"),
        "composer 2.11.3 (tampered)",
    )
    .unwrap();
    let plan = plan_install(&e.l, &cat, "stable").unwrap();
    let err = install(&e.installer(), &plan).unwrap_err();
    assert!(matches!(err, Error::ChecksumMismatch { .. }), "{err}");
    assert!(!Tool::Composer.dir(&e.l).join("composer-2.11.3").exists());
}

#[test]
fn a_phar_that_says_another_version_is_refused() {
    let e = env("composer-wrong-version");
    e.with_php();
    let cat = e.catalog();
    // Published as 2.11.3, but it is a 2.11.2.
    let phar = e.fetcher.dir.join(r"download\2.11.3\composer.phar");
    fs::write(&phar, "composer 2.11.2 (fake)").unwrap();
    let sha = sha256_file(&phar).unwrap();
    fs::write(
        e.fetcher
            .dir
            .join(r"download\2.11.3\composer.phar.sha256sum"),
        format!("{sha}  composer.phar\n"),
    )
    .unwrap();
    let err = install(&e.installer(), &plan_install(&e.l, &cat, "stable").unwrap()).unwrap_err();
    assert!(err.to_string().contains("not 2.11.3"), "{err}");
    assert!(!Tool::Composer.dir(&e.l).join("composer-2.11.3").exists());
}

#[test]
fn use_writes_the_fixed_launchers_and_saves_the_old_ones() {
    let e = env("composer-launchers");
    e.with_php();
    // The launchers of Composer's own installer are there (not Workbench's).
    let d = e.l.composer_dir();
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("composer.bat"),
        "@echo OFF\r\nphp \"%~dp0composer.phar\" %*\r\n",
    )
    .unwrap();
    fs::write(d.join("composer"), "#!/bin/sh\nphp composer.phar\n").unwrap();
    assert_eq!(launcher_state(&e.l), LauncherState::Other);

    let cat = e.catalog();
    install(&e.installer(), &plan_install(&e.l, &cat, "stable").unwrap()).unwrap();
    // Installed but not active: the old launchers are not touched.
    assert_eq!(launcher_state(&e.l), LauncherState::Other);
    use_version(&e.l, Tool::Composer, "2.11.3").unwrap();
    assert_eq!(launcher_state(&e.l), LauncherState::Ours);

    let bat = fs::read_to_string(d.join("composer.bat")).unwrap();
    assert!(bat.contains(MARKER));
    assert!(bat.contains(r"%~dp0current\composer.phar"));
    assert!(bat.contains("\r\n"), "cmd wants CRLF");
    for c in REFUSED {
        assert!(bat.contains(&format!("\"%~1\"==\"{c}\"")), "{c}");
    }
    let sh = fs::read_to_string(d.join("composer")).unwrap();
    assert!(sh.starts_with("#!/bin/sh\n") && !sh.contains('\r'));
    assert!(sh.contains("self-update|selfupdate|self-upgrade"));
    assert!(sh.contains("current/composer.phar"));

    // What was there is in data\backup, byte for byte.
    let backups: Vec<_> = fs::read_dir(e.l.backup_dir())
        .unwrap()
        .flatten()
        .filter(|b| b.file_name().to_string_lossy().ends_with("-composer"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        fs::read_to_string(backups[0].path().join("composer")).unwrap(),
        "#!/bin/sh\nphp composer.phar\n"
    );
    // Ours again: nothing is written and nothing is backed up.
    assert!(ensure_launchers(&e.l).unwrap().is_empty());
}

#[test]
fn an_update_stays_on_its_line_and_a_preview_is_not_one() {
    let e = env("composer-update");
    e.with_php();
    let cat = e.catalog();
    let ins = e.installer();
    // 2.11.0 is on the stable line: it goes to 2.11.3, never to the LTS.
    install(&ins, &plan_install(&e.l, &cat, "2.11.0").unwrap()).unwrap();
    // 2.2.33 is the newest of the LTS line: up to date.
    install(&ins, &plan_install(&e.l, &cat, "lts").unwrap()).unwrap();
    let found = discover(&e.l, Tool::Composer).unwrap();
    let old = found.resolve("2.11.0").unwrap();
    let up = plan_update(&e.l, &cat, old).unwrap().expect("newer");
    assert_eq!(up.install.release.name, "composer-2.11.3");
    let lts = found.resolve("2.2.33").unwrap();
    assert!(plan_update(&e.l, &cat, lts).unwrap().is_none());
}

#[test]
fn the_phar_is_the_current_one_or_the_loose_one() {
    let e = env("composer-resolver");
    e.with_php();
    assert_eq!(phar(&e.l), None);
    e.legacy("2.11.0");
    assert_eq!(phar(&e.l), Some(legacy_phar(&e.l)));
    assert_eq!(standing(&e.l).unwrap(), Standing::Unmanaged);
    let cat = e.catalog();
    install(&e.installer(), &plan_install(&e.l, &cat, "stable").unwrap()).unwrap();
    use_version(&e.l, Tool::Composer, "2.11.3").unwrap();
    assert_eq!(
        phar(&e.l),
        Some(Tool::Composer.current_link(&e.l).join("composer.phar"))
    );
    assert_eq!(standing(&e.l).unwrap(), Standing::Managed);
}

#[test]
fn migrates_the_loose_phar_without_downloading_or_deleting() {
    let e = env("composer-migrate");
    e.with_php();
    e.legacy("2.11.0");
    let loose = legacy_phar(&e.l);
    let loose_sha = sha256_file(&loose).unwrap();

    let plan = plan_migrate(&e.l, &FakeTool, &e.fetcher)
        .unwrap()
        .expect("a loose phar");
    assert_eq!(plan.version, "2.11.0");
    assert_eq!(plan.sha256, loose_sha);
    assert_eq!(plan.dest, e.l.composer_dir().join("composer-2.11.0"));
    assert_eq!(plan.launchers.len(), 2);
    // The plan changes nothing.
    assert!(loose.is_file() && !plan.dest.exists() && !plan.backup.exists());

    let out = apply_migrate(&e.l, &plan).unwrap();
    assert!(!loose.exists(), "moved, not copied");
    assert_eq!(
        sha256_file(&plan.dest.join("composer.phar")).unwrap(),
        loose_sha
    );
    assert_eq!(standing(&e.l).unwrap(), Standing::Managed);
    assert_eq!(launcher_state(&e.l), LauncherState::Ours);
    assert_eq!(out.launchers_written.len(), 2);
    // The old launchers and the list of moves are in the backup.
    assert!(plan.backup.join("composer.bat").is_file());
    assert!(plan.backup.join("moves.json").is_file());
    assert!(
        fs::read_to_string(plan.backup.join("composer"))
            .unwrap()
            .contains("${dir}/composer.phar")
    );
    // The manifest knows the verified hash, and the Doctor can compare it.
    assert_eq!(verify_current(&e.l).unwrap(), Integrity::Ok);
    fs::write(
        Tool::Composer.current_link(&e.l).join("composer.phar"),
        "composer 2.11.0 (changed)",
    )
    .unwrap();
    assert!(matches!(
        verify_current(&e.l).unwrap(),
        Integrity::Modified { .. }
    ));
    // Nothing is left to migrate.
    assert!(plan_migrate(&e.l, &FakeTool, &e.fetcher).unwrap().is_none());

    // Undo: the phar is where it was, the launchers are the old ones.
    fs::write(
        Tool::Composer.current_link(&e.l).join("composer.phar"),
        "composer 2.11.0 (fake)",
    )
    .unwrap();
    let undo = plan_undo(&plan.backup).unwrap();
    apply_undo(&e.l, &undo).unwrap();
    assert_eq!(sha256_file(&loose).unwrap(), loose_sha);
    assert!(!plan.dest.exists());
    assert!(!matches!(
        junction::read(&Tool::Composer.current_link(&e.l)),
        Ok(LinkState::Junction(_))
    ));
    assert_eq!(launcher_state(&e.l), LauncherState::Other);
    assert!(
        fs::read_to_string(e.l.composer_dir().join("composer.bat"))
            .unwrap()
            .contains("%~dp0composer.phar")
    );
    assert_eq!(standing(&e.l).unwrap(), Standing::Unmanaged);
}

#[test]
fn a_loose_phar_that_is_not_the_published_one_is_not_moved() {
    let e = env("composer-migrate-changed");
    e.with_php();
    e.legacy("2.11.0");
    // The site publishes 2.11.0; this one says 2.11.0 but is not it.
    fs::write(legacy_phar(&e.l), "composer 2.11.0 (changed by hand)").unwrap();
    let err = plan_migrate(&e.l, &FakeTool, &e.fetcher).unwrap_err();
    assert!(err.to_string().contains("publishes"), "{err}");
    assert!(legacy_phar(&e.l).is_file());
    // Without an active PHP its version cannot be read.
    let e2 = env("composer-migrate-nophp");
    e2.legacy("2.11.0");
    assert!(plan_migrate(&e2.l, &FakeTool, &e2.fetcher).is_err());
    // Nothing loose: nothing to do.
    let e3 = env("composer-migrate-none");
    e3.with_php();
    assert!(
        plan_migrate(&e3.l, &FakeTool, &e3.fetcher)
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_info_never_holds_a_token() {
    let e = env("composer-info");
    let home = e.l.composer_home();
    fs::create_dir_all(home.join(r"vendor\bin")).unwrap();
    fs::write(
        home.join("composer.json"),
        r#"{"require":{"laravel/installer":"^5.0","nesbot/carbon":"*"}}"#,
    )
    .unwrap();
    fs::write(home.join(r"vendor\bin\laravel"), "x").unwrap();
    fs::write(home.join(r"vendor\bin\laravel.bat"), "x").unwrap();
    fs::write(
        home.join("auth.json"),
        r#"{"github-oauth":{"github.com":"ghp_SECRETTOKEN123"},
            "http-basic":{"repo.example.test":{"username":"u","password":"SECRETPASSWORD"}}}"#,
    )
    .unwrap();
    let i = info(&e.l).unwrap();
    assert_eq!(i.globals.len(), 2);
    assert_eq!(i.bins, ["laravel"]);
    assert!(i.auth_file);
    let kinds: Vec<(&str, &str)> = i
        .auth
        .iter()
        .map(|a| (a.kind.as_str(), a.host.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("github-oauth", "github.com"),
            ("http-basic", "repo.example.test")
        ]
    );
    let json = serde_json::to_string(&i).unwrap();
    assert!(!json.contains("SECRET"), "{json}");
}
