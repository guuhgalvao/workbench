use std::fs;

use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress, Tools};
use crate::testing::{FakeTool, TestDir, fake_node_install, fake_yarn_install, fake_yarn_registry};

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

#[test]
fn parses_the_registry_lines_apart() {
    let t = TestDir::new("yarn-parse");
    fake_yarn_registry(&t.path, &["1.22.22", "1.22.19", "4.19.0", "3.8.7"]);
    let classic = fs::read_to_string(t.path.join(r"yarn\index.json")).unwrap();
    let r = parse_registry(&classic, true).unwrap();
    crate::testing::assert_package_owner(&r);
    let v: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(
        v,
        ["1.22.22", "1.22.19"],
        "the berry tag (2.4.3) is left out"
    );
    assert_eq!(r[0].name, "yarn-1.22.22");
    assert_eq!(r[0].file, "1.22.22/yarn-1.22.22.tgz");
    assert_eq!(r[0].date, "2024-03-09");
    assert!(r[0].integrity.as_deref().unwrap().starts_with("sha512-"));
    let berry = fs::read_to_string(t.path.join(r"@yarnpkg\cli-dist\index.json")).unwrap();
    let r = parse_registry(&berry, false).unwrap();
    crate::testing::assert_package_owner(&r);
    let v: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["4.19.0", "3.8.7"]);
    assert_eq!(
        r[0].url,
        "https://registry.npmjs.org/@yarnpkg/cli-dist/-/cli-dist-4.19.0.tgz"
    );
    // A pre-release, a tarball elsewhere or no SHA-512: left out.
    let odd = r#"{"versions":{
      "4.0.0-rc.1":{"dist":{"tarball":"https://registry.npmjs.org/@yarnpkg/cli-dist/-/cli-dist-4.0.0-rc.1.tgz","integrity":"sha512-x"}},
      "4.1.0":{"dist":{"tarball":"https://example.com/cli-dist-4.1.0.tgz","integrity":"sha512-x"}},
      "4.2.0":{"dist":{"tarball":"https://registry.npmjs.org/@yarnpkg/cli-dist/-/cli-dist-4.2.0.tgz","integrity":"sha1-x"}}}}"#;
    assert!(parse_registry(odd, false).unwrap().is_empty());
}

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
    fake_yarn_registry(
        &server,
        &["1.22.22", "1.22.19", "4.19.0", "4.18.1", "3.8.7"],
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
        tools::load_catalog(&self.l, Tool::Yarn, &self.fetcher, Refresh::Always).unwrap()
    }
}

#[test]
fn installs_both_lines_side_by_side_with_the_launchers() {
    let e = env("yarn-install");
    let cat = e.catalog();
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["4.19.0", "4.18.1", "3.8.7", "1.22.22", "1.22.19"]);
    assert!(cat.fetched_at.is_some());
    // No Node: the check cannot run.
    let plan = tools::plan_install(&e.l, &cat, "1").unwrap();
    assert!(matches!(
        tools::install(&e.installer(), &plan),
        Err(Error::BuildCheck { .. })
    ));
    fake_node_install(&e.l, "16.20.2", &[]);
    tools::use_version(&e.l, Tool::Node, "16").unwrap();
    let out = tools::install(&e.installer(), &plan).unwrap();
    assert_eq!(out.version_output, "1.22.22");
    assert_eq!(
        out.checksum_source,
        "registry.npmjs.org (integrity SHA-512)"
    );
    let dir = e.l.yarn_dir().join("yarn-1.22.22");
    assert!(
        dir.join(r"bin\yarn.js").is_file(),
        "the package root is dropped"
    );
    assert_eq!(
        launcher_state(&e.l),
        LauncherState::Ours,
        "written after the install"
    );
    // Yarn 4 needs Node 18: with only Node 16 the check refuses it.
    let plan4 = tools::plan_install(&e.l, &cat, "4").unwrap();
    assert_eq!(plan4.release.name, "yarn-4.19.0");
    assert!(tools::install(&e.installer(), &plan4).is_err());
    // A newer Node installed (not active) is enough.
    fake_node_install(&e.l, "24.22.3", &[]);
    let out = tools::install(&e.installer(), &plan4).unwrap();
    assert_eq!(out.version_output, "4.19.0");
    let found = tools::discover(&e.l, Tool::Yarn).unwrap();
    assert_eq!(found.installs.len(), 2);
    // An update stays in the major.
    let up = tools::plan_update(&e.l, &cat, found.resolve("1").unwrap()).unwrap();
    assert!(up.is_none(), "1.22.22 is the newest 1.x");
}

#[test]
fn a_wrong_integrity_is_refused() {
    let e = env("yarn-bad");
    fake_node_install(&e.l, "24.22.3", &[]);
    tools::use_version(&e.l, Tool::Node, "24").unwrap();
    // The tarball changes after the metadata was written.
    let tgz = e.fetcher.dir.join(r"yarn\-\yarn-1.22.22.tgz");
    let mut data = fs::read(&tgz).unwrap();
    data.push(0);
    fs::write(&tgz, data).unwrap();
    let cat = e.catalog();
    let plan = tools::plan_install(&e.l, &cat, "1.22.22").unwrap();
    assert!(matches!(
        tools::install(&e.installer(), &plan),
        Err(Error::IntegrityMismatch { .. })
    ));
    assert!(!e.l.yarn_dir().join("yarn-1.22.22").exists());
}

#[test]
fn resolves_the_version_of_a_project() {
    let t = TestDir::new("yarn-resolve");
    let l = t.layout();
    let p = t.path.join("projects");
    // Nothing installed.
    assert_eq!(resolve(&l, &p), Err(Refusal::NoVersion));
    fake_yarn_install(&l, "1.22.22");
    fake_yarn_install(&l, "4.19.0");
    fake_yarn_install(&l, "4.18.1");
    tools::use_version(&l, Tool::Yarn, "1").unwrap();

    // No setting: the active one.
    let none = p.join("plain");
    write(&none.join("package.json"), r#"{"name":"plain"}"#);
    assert!(matches!(
        resolve(&l, &none),
        Ok(Choice::Active { version, .. }) if version.to_string() == "1.22.22"
    ));

    // packageManager, installed (the Corepack hash ignored), also from a
    // workspace below it.
    let pinned = p.join("pinned");
    write(
        &pinned.join("package.json"),
        r#"{"packageManager":"yarn@4.18.1+sha512.abc"}"#,
    );
    write(&pinned.join(r"packages\a\package.json"), r#"{"name":"a"}"#);
    for dir in [pinned.clone(), pinned.join(r"packages\a")] {
        let c = resolve(&l, &dir).unwrap();
        assert!(
            matches!(&c, Choice::Pinned { version, .. } if version.to_string() == "4.18.1"),
            "{c:?}"
        );
        assert!(c.script().ends_with(r"yarn-4.18.1\bin\yarn.js"));
    }

    // Not installed: the newest of the major, with a warning.
    let near = p.join("near");
    write(
        &near.join("package.json"),
        r#"{"packageManager":"yarn@4.5.1"}"#,
    );
    let c = resolve(&l, &near).unwrap();
    assert!(matches!(&c, Choice::SameMajor { version, .. } if version.to_string() == "4.19.0"));
    assert!(
        c.warning()
            .unwrap()
            .contains("wb yarn install 4.5.1 --apply")
    );

    // A major that is not installed.
    let three = p.join("three");
    write(
        &three.join("package.json"),
        r#"{"packageManager":"yarn@3.8.7"}"#,
    );
    let r = resolve(&l, &three).unwrap_err();
    assert!(matches!(r, Refusal::NotInstalled { .. }));
    assert!(r.message().contains("wb yarn install 3.8.7 --apply"));

    // Another manager.
    let pnpm = p.join("pnpm");
    write(
        &pnpm.join("package.json"),
        r#"{"packageManager":"pnpm@12.22.0"}"#,
    );
    assert!(matches!(
        resolve(&l, &pnpm),
        Err(Refusal::OtherManager { manager, .. }) if manager == "pnpm"
    ));

    // A yarnPath wins over packageManager in the same folder.
    let own = p.join("own");
    write(
        &own.join("package.json"),
        r#"{"packageManager":"yarn@3.8.7"}"#,
    );
    write(
        &own.join(".yarnrc.yml"),
        "nodeLinker: node-modules\nyarnPath: .yarn/releases/yarn-3.8.7.cjs\n",
    );
    let r = resolve(&l, &own).unwrap_err();
    assert!(
        matches!(r, Refusal::YarnPathMissing { .. }),
        "the file is missing"
    );
    write(&own.join(r".yarn\releases\yarn-3.8.7.cjs"), "//");
    let c = resolve(&l, &own).unwrap();
    assert!(matches!(c, Choice::YarnPath { .. }));
    assert!(c.script().ends_with(r".yarn\releases\yarn-3.8.7.cjs"));
    assert_eq!(c.version(), None);

    // Not a version.
    let bad = p.join("bad");
    write(&bad.join("package.json"), r#"{"packageManager":"yarn@^4"}"#);
    assert!(matches!(resolve(&l, &bad), Err(Refusal::Invalid { .. })));
}

#[test]
fn reads_yarn_path_and_package_manager() {
    assert_eq!(
        yarn_path_of("a: 1\nyarnPath: \".yarn/releases/yarn-4.19.0.cjs\"\n").as_deref(),
        Some(".yarn/releases/yarn-4.19.0.cjs")
    );
    assert_eq!(yarn_path_of("  yarnPath: nested\n"), None, "not top-level");
    let t = TestDir::new("yarn-pm");
    let p = t.path.join("package.json");
    write(
        &p,
        "\u{feff}{\"packageManager\":\"yarn@1.22.22+sha512.a1b2\"}",
    );
    assert_eq!(
        package_manager_of(&p),
        Some(("yarn".to_string(), "1.22.22".to_string()))
    );
    write(&p, r#"{"packageManager":"@scope/pm@2.0.0"}"#);
    assert_eq!(
        package_manager_of(&p),
        Some(("@scope/pm".to_string(), "2.0.0".to_string()))
    );
    write(&p, r#"{"name":"x"}"#);
    assert_eq!(package_manager_of(&p), None);
}

#[test]
fn the_launcher_plans_the_run() {
    let t = TestDir::new("yarn-run");
    let l = t.layout();
    fake_yarn_install(&l, "1.22.22");
    fake_yarn_install(&l, "4.19.0");
    tools::use_version(&l, Tool::Yarn, "1").unwrap();
    let node16 = fake_node_install(&l, "16.20.2", &[]);
    let node24 = fake_node_install(&l, "24.22.3", &[]);
    let p = t.path.join("p");
    write(&p.join("package.json"), r#"{"name":"p"}"#);
    let path = std::env::join_paths([&node16]).unwrap();
    let none = |_: &str| false;

    // self-update is refused, whatever the project.
    for cmd in ["self-update", "SELFUPDATE", "self-upgrade"] {
        let e = plan_run(&l, &p, &[cmd.to_string()], Some(&path), &none).unwrap_err();
        assert_eq!(e, REFUSAL);
    }

    // Yarn 1 with the Node of the PATH, the folders of data\yarn.
    let r = plan_run(&l, &p, &["install".into()], Some(&path), &none).unwrap();
    assert_eq!(r.node, node16.join("node.exe"));
    assert!(r.args[0].ends_with(r"yarn-1.22.22\bin\yarn.js"));
    assert_eq!(r.args[1], "install");
    let names: Vec<&str> = r.env.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        names,
        [
            "YARN_CACHE_FOLDER",
            "YARN_GLOBAL_FOLDER",
            "YARN_PREFIX",
            "YARN_DISABLE_SELF_UPDATE_CHECK"
        ]
    );
    // A variable already set is left as it is.
    let has_cache = |k: &str| k == "YARN_CACHE_FOLDER";
    let r = plan_run(&l, &p, &[], Some(&path), &has_cache).unwrap();
    assert!(!r.env.iter().any(|(k, _)| k == "YARN_CACHE_FOLDER"));

    // Yarn 4 on Node 16 stops; on Node 24 it runs with the Berry folder only.
    write(
        &p.join("package.json"),
        r#"{"packageManager":"yarn@4.19.0"}"#,
    );
    let e = plan_run(&l, &p, &[], Some(&path), &none).unwrap_err();
    assert!(e.contains("needs Node 18.12 or newer"), "{e}");
    let path24 = std::env::join_paths([&node24]).unwrap();
    let r = plan_run(&l, &p, &[], Some(&path24), &none).unwrap();
    assert_eq!(
        r.env,
        [(
            "YARN_GLOBAL_FOLDER".to_string(),
            l.yarn_berry().display().to_string()
        )]
    );
    // Nothing in the project changed.
    assert_eq!(
        fs::read_to_string(p.join("package.json")).unwrap(),
        r#"{"packageManager":"yarn@4.19.0"}"#
    );
}

#[test]
fn launchers_call_wb_and_keep_other_files() {
    let t = TestDir::new("yarn-launchers");
    let l = t.layout();
    assert!(
        ensure_launchers(&l).unwrap().is_empty(),
        "nothing without a version"
    );
    assert_eq!(launcher_state(&l), LauncherState::Missing);
    fake_yarn_install(&l, "1.22.22");
    // A yarn.cmd of someone else is backed up before it is replaced.
    write(&l.yarn_dir().join("yarn.cmd"), "@echo other");
    let w = ensure_launchers(&l).unwrap();
    assert_eq!(w, ["yarn.cmd", "yarnpkg.cmd", "yarn"]);
    assert_eq!(launcher_state(&l), LauncherState::Ours);
    let cmd = fs::read_to_string(l.yarn_dir().join("yarn.cmd")).unwrap();
    assert!(cmd.contains("\"%~dp0..\\wb\\wb.exe\" yarn exec --dir \"%~dp0.\" -- %*"));
    assert!(cmd.contains("\r\n"));
    let sh = fs::read_to_string(l.yarn_dir().join("yarn")).unwrap();
    assert!(sh.starts_with("#!/bin/sh\n") && !sh.contains('\r'));
    let backups: Vec<_> = fs::read_dir(l.backup_dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(backups.iter().any(|b| b.ends_with("-yarn")), "{backups:?}");
    assert!(ensure_launchers(&l).unwrap().is_empty(), "nothing to do");
}
