use std::fs;

use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
use crate::platform::junction::{self, LinkState};
use crate::testing::{FakeTool, TestDir, fake_git_releases};
use crate::tools::{
    EntryState, Tools, UpdateOptions, apply_remove, apply_update, discover, entries, install,
    load_catalog, plan_install, plan_remove, plan_update,
};

struct Env {
    t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str, releases: &[(&str, &str)], unsigned: &[&str]) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    let server = t.path.join("server");
    fake_git_releases(&server, releases, unsigned);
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
            runner: &FakeTool,
        }
    }

    fn catalog(&self) -> ToolCatalog {
        load_catalog(&self.l, Tool::Git, &self.fetcher, Refresh::Always).unwrap()
    }
}

#[test]
fn tags_and_versions_follow_git_for_windows() {
    let v = parse_tag("v2.56.1.windows.2").unwrap();
    assert_eq!(v.to_string(), "2.56.1.2");
    assert_eq!(asset_name(&v), "PortableGit-2.56.1.2-64-bit.7z.exe");
    assert_eq!(version_text(&v), "git version 2.56.1.windows.2");
    assert_eq!(tag_of(&v), "v2.56.1.windows.2");
    // The first release of a Git version is just `2.56.1`.
    let first = parse_tag("v2.56.1.windows.1").unwrap();
    assert_eq!(first.to_string(), "2.56.1");
    assert_eq!(asset_name(&first), "PortableGit-2.56.1-64-bit.7z.exe");
    assert_eq!(version_text(&first), "git version 2.56.1.windows.1");
    assert_eq!(tag_of(&first), "v2.56.1.windows.1");
    assert!(first < v);
    // Release candidates and other tags are not versions.
    assert_eq!(parse_tag("v2.98.0-rc0.windows.1"), None);
    assert_eq!(parse_tag("v2.56.1"), None);
    assert_eq!(parse_tag("2.56.1.windows.1"), None);
}

#[test]
fn the_catalog_offers_only_the_newest_release() {
    let e = env(
        "git-catalog",
        &[
            ("v2.56.1.windows.2", "2.56.1.2"),
            ("v2.56.1.windows.1", "2.56.1"),
        ],
        &[],
    );
    let cat = e.catalog();
    crate::testing::assert_package_owner(&cat.releases);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["2.56.1.2"]);
    assert_eq!(cat.releases[0].name, "git-2.56.1.2-win-x64");
    assert_eq!(
        Tool::Git.path_entry(&e.l),
        Some(e.l.git_cmd_dir()),
        "the PATH entry is bin\\git\\current\\cmd"
    );
    // The list that was read stays in the cache for the Diagnóstico.
    let installed = Version::parse("2.56.1").unwrap();
    assert_eq!(
        newer_in_cache(&e.l, &installed).map(|v| v.to_string()),
        Some("2.56.1.2".into())
    );
    assert_eq!(newer_in_cache(&e.l, &cat.releases[0].version), None);
}

#[test]
fn the_release_candidate_is_never_offered() {
    let e = env("git-rc", &[("v2.56.1.windows.2", "2.56.1.2")], &[]);
    let api = e.fetcher.dir.join(r"repos\git-for-windows\git\releases");
    let mut rows: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(&api).unwrap()).unwrap();
    rows.insert(
        0,
        serde_json::json!({
            "tag_name": "v2.98.0-rc0.windows.1",
            "prerelease": true,
            "assets": [],
        }),
    );
    fs::write(&api, serde_json::to_string(&rows).unwrap()).unwrap();
    let cat = e.catalog();
    assert_eq!(cat.releases.len(), 1);
    assert_eq!(cat.releases[0].version.to_string(), "2.56.1.2");
}

#[test]
fn installs_one_version_activates_it_and_refuses_a_second() {
    let e = env("git-install", &[("v2.56.1.windows.2", "2.56.1.2")], &[]);
    let cat = e.catalog();
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    assert_eq!(plan.dest, e.l.root.join(r"bin\git\git-2.56.1.2-win-x64"));
    let out = install(&e.installer(), &plan).unwrap();
    assert_eq!(out.checksum_source, "github");
    assert_eq!(out.version_output, "git version 2.56.1.windows.2");
    assert_eq!(out.final_problem, None);
    assert!(out.dir.join(r"cmd\git.exe").is_file());
    // Nothing is left in staging.
    assert!(!e.l.staging_dir().join("git-2.56.1.2-win-x64").exists());

    // The one version is the active one, without any `use`.
    assert!(matches!(
        junction::read(&Tool::Git.current_link(&e.l)).unwrap(),
        LinkState::Junction(t) if t == out.dir
    ));
    assert!(e.l.git_cmd_dir().join("git.exe").is_file());

    // Its etc\gitconfig includes the settings of Workbench.
    assert!(has_include(&e.l, &out.dir));
    let text = fs::read_to_string(out.dir.join(r"etc\gitconfig")).unwrap();
    assert!(
        text.contains("helper = helper-selector"),
        "the original stays"
    );
    assert!(text.contains("[include]"), "{text}");

    // A second install is refused, for the same or another version.
    let err = plan_install(&e.l, &cat, "latest").unwrap_err();
    assert!(err.to_string().contains("only one version"), "{err}");
    let found = discover(&e.l, Tool::Git).unwrap();
    let list = entries(&cat, &e.l, &found, Some(out.name.as_str())).unwrap();
    assert!(matches!(
        list[0].state,
        EntryState::Installed { active: true }
    ));
}

#[test]
fn an_installer_without_the_signature_never_runs() {
    let e = env(
        "git-unsigned",
        &[("v2.56.1.windows.2", "2.56.1.2")],
        &["2.56.1.2"],
    );
    let cat = e.catalog();
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    let err = install(&e.installer(), &plan).unwrap_err();
    assert!(err.to_string().contains("Authenticode"), "{err}");
    assert!(!plan.dest.exists());
    // Nothing was unpacked in staging either (the installer never ran).
    let left = fs::read_dir(e.l.staging_dir())
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(left, 0);
}

#[test]
fn a_wrong_checksum_installs_nothing() {
    let e = env("git-badsum", &[("v2.56.1.windows.2", "2.56.1.2")], &[]);
    let exe = e.fetcher.dir.join(
        r"git-for-windows\git\releases\download\v2.56.1.windows.2\PortableGit-2.56.1.2-64-bit.7z.exe",
    );
    let cat = e.catalog();
    fs::write(&exe, "portablegit 2.56.1.2 (changed)").unwrap();
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    let err = install(&e.installer(), &plan).unwrap_err();
    assert!(matches!(err, Error::ChecksumMismatch { .. }), "{err}");
    assert!(!plan.dest.exists());
}

#[test]
fn update_replaces_the_version_and_trashes_the_old_one() {
    let e = env("git-update", &[("v2.56.1.windows.1", "2.56.1")], &[]);
    // The version of before.
    let old = plan_install(&e.l, &e.catalog(), "latest").unwrap();
    install(&e.installer(), &old).unwrap();
    assert!(e.l.root.join(r"bin\git\git-2.56.1-win-x64").is_dir());

    // The newer one appears in the catalog.
    fake_git_releases(
        &e.fetcher.dir,
        &[
            ("v2.56.1.windows.2", "2.56.1.2"),
            ("v2.56.1.windows.1", "2.56.1"),
        ],
        &[],
    );
    let cat = e.catalog();
    let found = discover(&e.l, Tool::Git).unwrap();
    let plan = plan_update(&e.l, &cat, &found.installs[0])
        .unwrap()
        .expect("newer");
    assert_eq!(plan.install.release.version.to_string(), "2.56.1.2");
    assert!(plan.active);
    let out = apply_update(
        &e.installer(),
        &plan,
        UpdateOptions {
            use_new: true,
            remove_old: true,
        },
    )
    .unwrap();
    assert!(out.switched && out.old_removed, "{:?}", out.remove_problem);

    let found = discover(&e.l, Tool::Git).unwrap();
    assert_eq!(found.installs.len(), 1, "one version only");
    assert_eq!(found.installs[0].version.to_string(), "2.56.1.2");
    assert!(!e.l.root.join(r"bin\git\git-2.56.1-win-x64").exists());
    assert!(
        e.t.path.join("trash").is_dir(),
        "the old one is in the trash"
    );
    assert!(matches!(
        junction::read(&Tool::Git.current_link(&e.l)).unwrap(),
        LinkState::Junction(t) if t == found.installs[0].dir
    ));
    // The include is in the new version too.
    assert!(has_include(&e.l, &found.installs[0].dir));
    // And nothing newer is left.
    assert!(
        plan_update(&e.l, &cat, &found.installs[0])
            .unwrap()
            .is_none()
    );
}

#[test]
fn removing_the_only_version_removes_the_junction_and_not_the_settings() {
    let e = env("git-remove", &[("v2.56.1.windows.2", "2.56.1.2")], &[]);
    let plan = plan_install(&e.l, &e.catalog(), "latest").unwrap();
    install(&e.installer(), &plan).unwrap();
    fs::create_dir_all(e.l.git_etc_dir()).unwrap();
    fs::write(e.l.git_config(), "[core]\n\tautocrlf = true\n").unwrap();

    let rm = plan_remove(&e.l, Tool::Git, "2.56.1.2").unwrap();
    apply_remove(&e.l, Tool::Git, &rm, &e.trash).unwrap();
    assert!(!plan.dest.exists());
    assert_eq!(
        junction::read(&Tool::Git.current_link(&e.l)).unwrap(),
        LinkState::Missing
    );
    assert!(e.l.git_config().is_file(), "the settings of Workbench stay");
}

const SYSTEM_GITCONFIG: &str = "[core]\n\
\tautocrlf = true\n\
\teditor = \"C:/Program Files/Microsoft VS Code/bin/code\" --wait\n\
\tsymlinks = false\n\
[http]\n\
\tsslBackend = openssl\n\
\tsslCAInfo = C:/Program Files/Git/mingw64/etc/ssl/certs/ca-bundle.crt\n\
[init]\n\
\tdefaultBranch = master\n\
[pull]\n\
\trebase = false\n\
[credential]\n\
\thelper = manager\n\
[credential \"https://dev.azure.com\"]\n\
\tuseHttpPath = true\n";

#[test]
fn the_system_settings_are_migrated_with_a_diff_and_without_the_ca_file() {
    let t = TestDir::new("git-system-config");
    let l = t.layout();
    let src = t.path.join("system-gitconfig");
    fs::write(&src, SYSTEM_GITCONFIG).unwrap();

    let plan = system::plan(&l, Some(&src)).unwrap();
    assert!(!plan.exists && !plan.is_noop());
    let kept: Vec<&str> = plan.migrated.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        kept,
        [
            "core.autocrlf",
            "core.editor",
            "init.defaultBranch",
            "pull.rebase"
        ]
    );
    assert!(plan.new.contains("autocrlf = true"));
    assert!(plan.new.contains("defaultBranch = master"));
    assert!(plan.new.contains("sslBackend = schannel"), "{}", plan.new);
    assert!(!plan.new.to_ascii_lowercase().contains("sslcainfo"));
    assert!(!plan.new.contains("openssl"));
    // The GCM replaces the helper the portable package sets.
    assert!(
        plan.new.contains("helper =\n\thelper = manager"),
        "{}",
        plan.new
    );
    assert!(!plan.hunks.is_empty(), "the diff is shown before writing");
    // Planning writes nothing.
    assert!(!l.git_config().exists());

    system::apply(&l, &plan).unwrap();
    assert_eq!(fs::read_to_string(l.git_config()).unwrap(), plan.new);

    // The file is Workbench's from now on: a second plan keeps it.
    fs::write(l.git_config(), "[user]\n\tname = kept\n").unwrap();
    let again = system::plan(&l, Some(&src)).unwrap();
    assert!(again.exists && again.is_noop());
    system::apply(&l, &again).unwrap();
    assert_eq!(
        fs::read_to_string(l.git_config()).unwrap(),
        "[user]\n\tname = kept\n"
    );
}

#[test]
fn without_a_system_git_only_the_defaults_are_written() {
    let t = TestDir::new("git-system-default");
    let l = t.layout();
    let plan = system::plan(&l, None).unwrap();
    assert!(plan.from.is_none() && plan.migrated.is_empty());
    assert!(plan.new.contains("autocrlf = true"));
    assert!(plan.new.contains("sslBackend = schannel"));
    assert!(!plan.new.contains("editor"));
}

#[test]
fn repair_writes_the_include_and_the_settings() {
    let e = env("git-repair", &[("v2.56.1.windows.2", "2.56.1.2")], &[]);
    let plan = plan_install(&e.l, &e.catalog(), "latest").unwrap();
    let out = install(&e.installer(), &plan).unwrap();
    // The settings file is not there yet: the plan has both parts.
    let repair = plan_repair(&e.l, None).unwrap();
    assert!(repair.include_in.is_none(), "install already included it");
    assert!(!repair.system.is_noop());
    apply_repair(&e.l, &repair).unwrap();
    assert!(e.l.git_config().is_file());
    assert!(plan_repair(&e.l, None).unwrap().is_noop());

    // An update that left the include out (the file was edited by hand).
    let cfg = out.dir.join(r"etc\gitconfig");
    fs::write(&cfg, "[core]\n\tsymlinks = false\n").unwrap();
    let repair = plan_repair(&e.l, None).unwrap();
    assert_eq!(repair.include_in.as_deref(), Some(out.dir.as_path()));
    apply_repair(&e.l, &repair).unwrap();
    assert!(has_include(&e.l, &out.dir));
    let text = fs::read_to_string(&cfg).unwrap();
    assert!(
        text.starts_with("[core]\n\tsymlinks = false\n[include]"),
        "{text}"
    );
}

#[test]
fn the_include_uses_forward_slashes() {
    let t = TestDir::new("git-include-text");
    let l = t.layout();
    let text = include_text(&l);
    assert!(text.starts_with("[include]\n\tpath = "));
    assert!(!text.contains('\\'), "{text}");
    assert!(text.trim_end().ends_with("etc/git/gitconfig"));
}

/// With a PortableGit downloaded by hand: `$env:WB_GIT_INSTALLER = <...>\PortableGit-<v>-64-bit.7z.exe;
/// cargo test -p workbench-core real_git -- --ignored`. The real signature,
/// the real self-extractor into a temporary folder, and the real checks.
#[test]
#[ignore = "needs WB_GIT_INSTALLER (a downloaded PortableGit-<v>-64-bit.7z.exe)"]
fn real_git_installer_is_signed_unpacks_and_answers() {
    use crate::platform::exec::{RealRunner, Runner};
    let exe =
        std::path::PathBuf::from(std::env::var("WB_GIT_INSTALLER").expect("WB_GIT_INSTALLER"));
    let name = exe.file_name().unwrap().to_string_lossy().into_owned();
    let v = name
        .strip_prefix("PortableGit-")
        .and_then(|n| n.strip_suffix("-64-bit.7z.exe"))
        .and_then(Version::parse_with_update)
        .expect("a PortableGit-<v>-64-bit.7z.exe name");
    let signer = RealRunner.signer(&exe).unwrap().expect("a valid signature");
    assert!(signer.contains(SIGNER), "{signer}");

    let t = TestDir::new("git-real");
    let l = t.layout();
    let ins = ToolInstaller {
        layout: &l,
        tools: Tools {
            fetcher: &DirFetcher {
                dir: t.path.clone(),
            },
            trash: &FolderTrash {
                dir: t.path.join("trash"),
            },
            progress: &NoProgress,
        },
        runner: &RealRunner,
    };
    let staging = t.path.join("staging");
    assert!(GitHooks.extract(&ins, &exe, &staging).unwrap());
    let line = check_build(&RealRunner, &name, &v, &staging).unwrap();
    assert_eq!(line, version_text(&v));
    write_include(&l, &staging).unwrap();
    assert!(has_include(&l, &staging));
    // The include is read by the real Git and nothing of the user is.
    let out = RealRunner
        .run(
            &staging.join(r"cmd\git.exe"),
            &[
                "config".into(),
                "--system".into(),
                "--get-all".into(),
                "include.path".into(),
            ],
            &[("GIT_CONFIG_GLOBAL".into(), "NUL".into())],
        )
        .unwrap();
    assert!(out.stdout.contains("etc/git/gitconfig"), "{out:?}");
}
