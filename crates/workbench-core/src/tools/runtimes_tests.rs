//! Bun and Deno (phase 19): the install from the GitHub digest, the seal, the
//! integration, the Diagnostic, the caches and the projects.

use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress, Tools};
use crate::testing::TestDir;
use std::fs;

struct Env {
    #[allow(dead_code)]
    t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    let server = t.path.join("server");
    crate::testing::fake_bun_releases(&server, &["1.4.5", "1.4.4", "1.3.9"]);
    crate::testing::fake_deno_releases(&server, &["2.9.8", "2.9.7", "2.8.4"]);
    Env {
        fetcher: DirFetcher { dir: server },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        l,
        t,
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
            runner: &crate::testing::FakeTool,
        }
    }

    fn catalog(&self, t: Tool) -> ToolCatalog {
        load_catalog(&self.l, t, &self.fetcher, Refresh::Always).unwrap()
    }
}

struct NoProbe;
impl crate::php::profile::ModuleProbe for NoProbe {
    fn builtins(&self, _: &crate::php::discovery::PhpInstall) -> crate::Result<Vec<String>> {
        Ok(vec![])
    }
}

#[test]
fn bun_installs_from_the_digest_with_bunx_and_a_seal() {
    let e = env("rt-bun");
    let cat = e.catalog(Tool::Bun);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["1.4.5", "1.4.4", "1.3.9"]);
    let out = install(&e.installer(), &plan_install(&e.l, &cat, "latest").unwrap()).unwrap();
    assert_eq!(out.checksum_source, "github");
    assert_eq!(out.version_output, "1.4.5");
    let dir = e.l.bun_dir().join("bun-1.4.5-win-x64");
    assert!(dir.join("bun.exe").is_file(), "the zip folder is flattened");
    assert!(dir.join("bunx.exe").is_file());
    assert_eq!(
        crate::tools::seal::verify(&dir, "bun.exe"),
        crate::tools::seal::Sealed::Ok
    );
    // A line is major.minor: 1.4.x is one, 1.3.x another.
    let found = discover(&e.l, Tool::Bun).unwrap();
    assert_eq!(Tool::Bun.line_of(&found.installs[0].version), "1.4");
    // An update stays in the line: 1.3.9 is the newest of 1.3, never 1.4.
    install(&e.installer(), &plan_install(&e.l, &cat, "1.3.9").unwrap()).unwrap();
    let found = discover(&e.l, Tool::Bun).unwrap();
    let old = found.resolve("1.3.9").unwrap().clone();
    assert!(plan_update(&e.l, &cat, &old).unwrap().is_none());
}

#[test]
fn deno_installs_from_the_digest_and_a_wrong_hash_is_refused() {
    let e = env("rt-deno");
    let cat = e.catalog(Tool::Deno);
    assert_eq!(cat.releases.len(), 3);
    let out = install(&e.installer(), &plan_install(&e.l, &cat, "2.9").unwrap()).unwrap();
    assert!(
        out.version_output.starts_with("deno 2.9.8 "),
        "{}",
        out.version_output
    );
    let dir = e.l.deno_dir().join("deno-2.9.8-win-x64");
    assert!(dir.join("deno.exe").is_file());
    assert_eq!(
        crate::tools::seal::verify(&dir, "deno.exe"),
        crate::tools::seal::Sealed::Ok
    );
    // A program without a valid signature is refused (the fake says so).
    let bad = e.t.path.join("unsigned");
    fs::create_dir_all(&bad).unwrap();
    let v = crate::util::semver::Version::parse("2.9.8").unwrap();
    fs::write(bad.join("deno.exe"), "deno 2.9.8 unsigned").unwrap();
    let err = crate::tools::deno::check_build(&e.l, &crate::testing::FakeTool, "deno", &v, &bad)
        .unwrap_err()
        .to_string();
    assert!(err.contains("no valid Authenticode signature"), "{err}");
    fs::write(bad.join("bun.exe"), "bun 1.4.5 unsigned").unwrap();
    let v = crate::util::semver::Version::parse("1.4.5").unwrap();
    assert!(
        crate::tools::bun::check_build(&e.l, &crate::testing::FakeTool, "bun", &v, &bad).is_err()
    );
    // The zip changed after the catalog was read: refused, nothing installed.
    let zip = e
        .fetcher
        .dir
        .join(r"denoland\deno\releases\download\v2.8.4")
        .join(crate::tools::deno::ASSET);
    crate::testing::write_zip(&zip, &[("deno.exe".into(), b"deno 6.6.6".to_vec())]);
    assert!(install(&e.installer(), &plan_install(&e.l, &cat, "2.8").unwrap()).is_err());
    assert!(!e.l.deno_dir().join("deno-2.8.4-win-x64").exists());
}

#[test]
fn the_variables_of_bun_and_deno_are_written_only_with_the_tools() {
    use crate::integration::{IntegrateOptions, apply_integrate, env_vars, plan_integrate};
    use crate::platform::env::ValueKind;
    let w = crate::testing::TestKey::new("rt-vars");
    let t = TestDir::new("rt-vars");
    let l = t.layout();
    let names =
        |l: &Layout| -> Vec<&'static str> { env_vars(l).into_iter().map(|(n, _)| n).collect() };
    assert!(!names(&l).contains(&"BUN_INSTALL"));
    assert!(!names(&l).contains(&"DENO_DIR"));
    crate::testing::fake_bun_install(&l, "1.4.5");
    crate::testing::fake_deno_install(&l, "2.9.8");
    let n = names(&l);
    for v in [
        "BUN_INSTALL",
        "DENO_DIR",
        "DENO_INSTALL_ROOT",
        "DENO_NO_UPDATE_CHECK",
    ] {
        assert!(n.contains(&v), "{v} in {n:?}");
    }
    w.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    w.set_system_path(r"C:\Windows", ValueKind::Sz);
    let plan = plan_integrate(&l, &w.user(), &w.system()).unwrap();
    assert!(matches!(
        &plan.bun_junction,
        crate::integration::JunctionPlan::Create { default, .. } if default == "bun-1.4.5-win-x64"
    ));
    let out = apply_integrate(&l, &plan, &IntegrateOptions::default()).unwrap();
    assert_eq!(
        out.bun_junction_created.unwrap(),
        l.bun_dir().join("bun-1.4.5-win-x64")
    );
    assert_eq!(
        out.deno_junction_created.unwrap(),
        l.deno_dir().join("deno-2.9.8-win-x64")
    );
    assert_eq!(
        crate::platform::env::read(&w.user(), "BUN_INSTALL")
            .unwrap()
            .unwrap()
            .raw,
        l.bun_home().to_string_lossy()
    );
}

#[test]
fn the_doctor_tells_a_replaced_program_and_a_missing_path() {
    use crate::doctor::{Check, run};
    let t = TestDir::new("rt-doctor");
    let l = t.layout();
    let k = crate::testing::TestKey::new("rt-doctor");
    k.set_user_path(r"C:\Users\x\bin", crate::platform::env::ValueKind::Sz);
    k.set_system_path(r"C:\Windows", crate::platform::env::ValueKind::Sz);
    let go = |l: &Layout| -> Vec<&'static str> {
        run(&crate::doctor::DoctorEnv {
            layout: l,
            user: k.user(),
            system: k.system(),
            vc: None,
            probe: &NoProbe,
            git_global: None,
        })
        .into_iter()
        .map(|f| f.code)
        .filter(|c| c.starts_with("bun-") || c.starts_with("deno-"))
        .collect()
    };
    assert!(go(&l).is_empty(), "nothing installed, nothing to say");
    let dir = crate::testing::fake_bun_install(&l, "1.4.5");
    crate::testing::fake_deno_install(&l, "2.9.8");
    let c = go(&l);
    for want in [
        "bun-junction-missing",
        "bun-path-missing",
        "bun-env-missing",
        "deno-junction-missing",
        "deno-path-missing",
        "deno-env-missing",
    ] {
        assert!(c.contains(&want), "{want} in {c:?}");
    }
    assert!(!c.contains(&"bun-modified"));
    // `bun upgrade` replaces bun.exe behind Workbench's back.
    crate::platform::junction::switch(&l.bun_current_link(), &dir).unwrap();
    fs::write(dir.join("bun.exe"), "bun 1.5.0").unwrap();
    assert!(go(&l).contains(&"bun-modified"));
    assert_eq!(Check::of("bun-modified"), Check::Node);
    assert_eq!(Check::of("deno-path-missing"), Check::Node);
}

#[test]
fn the_caches_of_bun_and_deno_go_for_good_and_the_programs_stay() {
    use crate::cleanup::{Category, Outcome, RunTools, ScanOptions, run, scan};
    let t = TestDir::new("rt-cleanup");
    let l = t.layout();
    for (dir, file) in [
        (l.bun_cache(), "pkg.tgz"),
        (l.deno_cache(), r"npm\registry\x.json"),
        (l.bun_global_bin(), "tool.exe"),
        (l.deno_global_bin(), "tool.exe"),
    ] {
        let p = dir.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "01234567").unwrap();
    }
    let s = scan(
        &l,
        &ScanOptions {
            window_open: Some(false),
            ..ScanOptions::default()
        },
        &crate::install::download::NoProgress,
    )
    .unwrap();
    let items: Vec<_> = s
        .items
        .iter()
        .filter(|i| matches!(i.category, Category::Bun | Category::Deno))
        .collect();
    let kinds: Vec<&str> = items.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(kinds, ["bun-cache", "deno-cache"]);
    let r = run(
        &l,
        &items,
        &RunTools {
            trash: &FolderTrash {
                dir: t.path.join("trash"),
            },
            runner: &crate::testing::FakeTool,
            progress: &crate::install::download::NoProgress,
        },
    );
    assert!(
        r.results.iter().all(|x| x.outcome == Outcome::Removed),
        "{r:?}"
    );
    assert!(!l.bun_cache().join("pkg.tgz").exists());
    assert!(l.deno_cache().is_dir(), "the folder stays");
    assert!(l.bun_global_bin().join("tool.exe").is_file());
    assert!(l.deno_global_bin().join("tool.exe").is_file());
    assert_eq!(Category::parse("deno"), Some(Category::Deno));
}

#[test]
fn projects_of_bun_and_deno_say_when_the_tool_is_missing() {
    use crate::projects::list;
    let t = TestDir::new("rt-projects");
    let l = t.layout();
    let apps = l.apps_dir();
    for (name, files) in [
        (
            "b",
            vec![
                ("package.json", r#"{"scripts":{"dev":"bun --hot x.ts"}}"#),
                ("bun.lock", ""),
            ],
        ),
        (
            "d",
            vec![("deno.json", r#"{"tasks":{"dev":"deno run x.ts"}}"#)],
        ),
    ] {
        for (f, text) in files {
            let p = apps.join(name).join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
    }
    let codes = |l: &Layout, n: &str| -> Vec<String> {
        list(l)
            .unwrap()
            .into_iter()
            .find(|p| p.name == n)
            .unwrap()
            .issues
            .into_iter()
            .map(|i| i.code)
            .collect()
    };
    assert!(codes(&l, "b").contains(&"bun-missing".to_string()));
    assert!(codes(&l, "d").contains(&"deno-missing".to_string()));
    crate::testing::fake_bun_install(&l, "1.4.5");
    crate::testing::fake_deno_install(&l, "2.9.8");
    assert!(!codes(&l, "b").contains(&"bun-missing".to_string()));
    assert!(!codes(&l, "d").contains(&"deno-missing".to_string()));
    // Bun counts as an installed manager for the default.
    assert!(crate::projects::manager::installed(
        &l,
        crate::appsettings::PackageManager::Bun
    ));
    let _ = &t;
}
