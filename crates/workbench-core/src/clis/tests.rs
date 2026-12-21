use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::account::{AccountState, looks_secret, parse};
use super::catalog::{self, Catalog};
use super::detect::{DetectEnv, Origin, expand};
use super::install::{self as engine, InstallPlan};
use super::manifest::Parse;
use super::*;
use crate::error::{Error, Result};
use crate::install::download::{
    DirFetcher, FolderTrash, NoProgress, Tools, Trash, check_url, sha256_file,
};
use crate::php::catalog::Refresh;
use crate::platform::env::ValueKind;
use crate::platform::exec::{Output, Runner};
use crate::testing::{TestDir, TestKey, write_zip};
use crate::tools::ToolInstaller;

// --------------------------------------------------------------- fixtures

/// The three shapes of the managed CLIs (phase 25): a GitHub zip with the
/// program in `bin`, a GitHub zip with it at the top and an alias, and a
/// loose program with a `.sha256` next to it and versions in `stable*.txt`.
const ZIP_IN_BIN: &str = r#"{
  "id": "gh", "label": "GitHub CLI", "names": ["gh.exe"], "link": "https://cli.github.com/",
  "version": { "kind": "fileVersion" },
  "managed": {
    "source": { "kind": "github", "repo": "cli/cli", "tagPrefix": "v", "asset": "gh_{v}_windows_amd64.zip" },
    "exe": "gh.exe", "inner": "bin", "signer": ["Fake Publisher"], "seal": true,
    "check": { "args": ["--version"], "pattern": "gh version (\\d+\\.\\d+\\.\\d+)" },
    "env": [["GH_NO_UPDATE_NOTIFIER", "1"]]
  },
  "account": { "args": ["auth", "status"], "network": false, "parse": { "kind": "after", "prefix": "Logged in to github.com account " } }
}"#;

const ZIP_WITH_ALIAS: &str = r#"{
  "id": "flyctl", "label": "flyctl", "names": ["fly.exe", "flyctl.exe"], "link": "https://fly.io/docs/flyctl/",
  "managed": {
    "source": { "kind": "github", "repo": "superfly/flyctl", "tagPrefix": "v", "asset": "flyctl_{v}_Windows_x86_64.zip" },
    "exe": "flyctl.exe", "aliases": ["fly.exe"],
    "check": { "args": ["version"], "pattern": "flyctl v(\\d+\\.\\d+\\.\\d+)" }
  }
}"#;

const LOOSE_EXE: &str = r#"{
  "id": "kubectl", "label": "kubectl", "names": ["kubectl.exe"], "link": "https://kubernetes.io/docs/tasks/tools/",
  "managed": {
    "source": { "kind": "stableTxt", "base": "https://dl.k8s.io/release", "lines": 2, "file": "v{v}/bin/windows/amd64/kubectl.exe" },
    "exe": "kubectl.exe",
    "check": { "args": ["version", "--client"], "pattern": "Client Version: v(\\d+\\.\\d+\\.\\d+)" }
  }
}"#;

fn cli(json: &str) -> Cli {
    serde_json::from_str(json).expect("fixture manifest")
}

/// The fake programs: the file says `<name> <version>`, and `unsigned` in it
/// leaves it without a signature.
struct Fake;

impl Runner for Fake {
    fn run(&self, exe: &Path, args: &[String], _: &[(String, String)]) -> Result<Output> {
        let text = fs::read_to_string(exe).unwrap_or_default();
        let v = text.split_whitespace().nth(1).unwrap_or("?").to_string();
        let name = exe.file_name().unwrap().to_string_lossy().to_lowercase();
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let stdout = match (name.as_str(), &a[..]) {
            ("gh.exe", ["--version"]) => format!("gh version {v} (2026-12-04)\n"),
            ("gh.exe", ["auth", "status"]) => "github.com\n  Logged in to github.com account someone (keyring)\n  - Token: gho_************************************\n".into(),
            ("flyctl.exe", ["version"]) => format!("flyctl v{v} windows/amd64\n"),
            ("kubectl.exe", ["version", "--client"]) => format!("Client Version: v{v}\nKustomize Version: v5\n"),
            ("aws.exe", ["--version"]) => format!("aws-cli/{v} Python/3.13 Windows/11\n"),
            _ => String::new(),
        };
        Ok(Output {
            code: 0,
            stdout,
            stderr: String::new(),
        })
    }

    fn file_version(&self, exe: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        let text = fs::read_to_string(exe).unwrap_or_default();
        let v = text.split_whitespace().nth(1).unwrap_or("");
        let n: Vec<u16> = v.split('.').filter_map(|p| p.parse().ok()).collect();
        Ok((n.len() == 3).then(|| (n[0], n[1], n[2], 0)))
    }

    fn signer(&self, exe: &Path) -> Result<Option<String>> {
        let text = fs::read_to_string(exe).unwrap_or_default();
        Ok((!text.contains("unsigned")).then(|| "CN=Fake Publisher, O=Fake".to_string()))
    }
}

/// A Recycle Bin that refuses (a program of the old version in use).
struct Refuses;

impl Trash for Refuses {
    fn trash(&self, path: &Path) -> Result<()> {
        Err(Error::Trash {
            path: path.to_path_buf(),
            message: "in use".into(),
        })
    }
}

fn github_release(
    server: &Path,
    repo: &str,
    tag: &str,
    asset: &str,
    files: &[(&str, String)],
) -> serde_json::Value {
    let zip = server.join(format!(
        r"{}\releases\download\{tag}\{asset}",
        repo.replace('/', "\\")
    ));
    write_zip(
        &zip,
        &files
            .iter()
            .map(|(n, t)| (n.to_string(), t.clone().into_bytes()))
            .collect::<Vec<_>>(),
    );
    serde_json::json!({
        "tag_name": tag,
        "prerelease": false,
        "published_at": "2026-12-04T10:00:00Z",
        "assets": [{
            "name": asset,
            "browser_download_url": format!("https://github.com/{repo}/releases/download/{tag}/{asset}"),
            "size": fs::metadata(&zip).unwrap().len(),
            "digest": format!("sha256:{}", sha256_file(&zip).unwrap()),
        }]
    })
}

fn write_api(server: &Path, repo: &str, rows: Vec<serde_json::Value>) {
    let api = server.join(format!(r"repos\{}\releases", repo.replace('/', "\\")));
    fs::create_dir_all(api.parent().unwrap()).unwrap();
    fs::write(api, serde_json::to_string(&rows).unwrap()).unwrap();
}

fn fake_gh(server: &Path, versions: &[&str], unsigned: &[&str]) {
    let rows = versions
        .iter()
        .map(|v| {
            let mark = if unsigned.contains(v) {
                " unsigned"
            } else {
                ""
            };
            github_release(
                server,
                "cli/cli",
                &format!("v{v}"),
                &format!("gh_{v}_windows_amd64.zip"),
                &[
                    ("bin/gh.exe", format!("gh {v}{mark}")),
                    ("LICENSE", "MIT".into()),
                ],
            )
        })
        .collect();
    write_api(server, "cli/cli", rows);
}

fn fake_flyctl(server: &Path, v: &str) {
    let row = github_release(
        server,
        "superfly/flyctl",
        &format!("v{v}"),
        &format!("flyctl_{v}_Windows_x86_64.zip"),
        &[
            ("flyctl.exe", format!("flyctl {v}")),
            ("wintun.dll", "dll".into()),
        ],
    );
    write_api(server, "superfly/flyctl", vec![row]);
}

/// `release\stable.txt`, one `stable-1.N.txt` per line, each `kubectl.exe`
/// and its `.sha256` (`bad`: a wrong one).
fn fake_k8s(server: &Path, newest: &str, older: &[&str], bad: &[&str]) {
    let rel = server.join("release");
    fs::create_dir_all(&rel).unwrap();
    fs::write(rel.join("stable.txt"), format!("v{newest}\n")).unwrap();
    for v in std::iter::once(&newest).chain(older) {
        let minor = v.split('.').nth(1).unwrap();
        fs::write(rel.join(format!("stable-1.{minor}.txt")), format!("v{v}")).unwrap();
        let dir = rel.join(format!(r"v{v}\bin\windows\amd64"));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("kubectl.exe");
        fs::write(&exe, format!("kubectl {v}")).unwrap();
        let sha = if bad.contains(v) {
            "0".repeat(64)
        } else {
            sha256_file(&exe).unwrap()
        };
        fs::write(dir.join("kubectl.exe.sha256"), sha).unwrap();
    }
}

struct Env {
    _t: TestDir,
    l: crate::layout::Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    Env {
        fetcher: DirFetcher {
            dir: t.path.join("server"),
        },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        l,
        _t: t,
    }
}

impl Env {
    fn installer<'a>(&'a self, trash: &'a dyn Trash) -> ToolInstaller<'a> {
        ToolInstaller {
            layout: &self.l,
            tools: Tools {
                fetcher: &self.fetcher,
                trash,
                progress: &NoProgress,
            },
            runner: &Fake,
        }
    }

    fn catalog(&self, c: &Cli) -> Catalog {
        catalog::load(&self.l, c, &self.fetcher, Refresh::Always).unwrap()
    }

    fn install(&self, c: &Cli, query: Option<&str>) -> Result<engine::InstallOutcome> {
        let plan = plan_install(&self.l, c, &self.catalog(c), query)?;
        install(&self.installer(&self.trash), c, &plan)
    }
}

// ------------------------------------------------------------- manifests

#[test]
fn the_embedded_manifests_are_whole() {
    let all = all();
    assert!(all.len() >= 9);
    let mut ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), all.len(), "one id per CLI");
    for c in all {
        assert!(!c.names.is_empty(), "{}", c.id);
        assert!(c.link.starts_with("https://"), "{}", c.id);
        assert!(c.id.chars().all(|ch| ch.is_ascii_lowercase()), "{}", c.id);
        // The account of a CLI that only goes to the network says so.
        if let Some(a) = &c.account {
            assert!(!a.args.is_empty(), "{}", c.id);
        }
        if let Some(manifest::VersionHow::Run(r)) = &c.version {
            assert!(regex::Regex::new(&r.pattern).is_ok(), "{}", c.id);
        }
    }
    assert!(find("AWS").is_some(), "case is ignored");
}

/// Every address a managed manifest downloads from is an approved origin
/// (rule 5); the fixtures are checked the same way.
#[test]
fn the_managed_manifests_only_use_approved_origins() {
    let fixtures = [cli(ZIP_IN_BIN), cli(ZIP_WITH_ALIAS), cli(LOOSE_EXE)];
    let embedded: Vec<&Cli> = managed().collect();
    for c in embedded.into_iter().chain(fixtures.iter()) {
        let m = c.managed.as_ref().unwrap();
        let v = crate::util::semver::Version::parse("1.2.3").unwrap();
        let urls: Vec<String> = match &m.source {
            manifest::Source::Github { repo, asset, .. } => vec![
                catalog::releases_url(repo),
                format!(
                    "https://github.com/{repo}/releases/download/v1.2.3/{}",
                    asset.replace("{v}", "1.2.3")
                ),
            ],
            manifest::Source::StableTxt { base, file, .. } => vec![
                format!("{base}/stable.txt"),
                format!("{base}/stable-1.2.txt"),
                format!("{base}/{}", file.replace("{v}", &v.to_string())),
                format!("{base}/{}.sha256", file.replace("{v}", &v.to_string())),
            ],
        };
        for u in urls {
            assert!(check_url(&u).is_ok(), "{}: {u}", c.id);
        }
    }
    assert!(check_url("https://dl.k8s.io/other/stable.txt").is_err());
    assert!(check_url("https://github.com/cli/other/releases/download/x").is_err());
}

#[test]
fn a_manifest_with_an_unknown_key_is_refused() {
    let bad = ZIP_WITH_ALIAS.replace("\"aliases\"", "\"script\"");
    assert!(serde_json::from_str::<Cli>(&bad).is_err());
}

// --------------------------------------------------------------- install

#[test]
fn a_zip_with_bin_installs_one_version_and_updates_in_place() {
    let e = env("clis-gh");
    let c = cli(ZIP_IN_BIN);
    fake_gh(&e.fetcher.dir, &["2.81.0", "2.80.1"], &[]);
    let cat = e.catalog(&c);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["2.81.0", "2.80.1"]);

    let out = e.install(&c, Some("2.80")).unwrap();
    assert_eq!(out.name, "gh-2.80.1-win-x64");
    assert!(out.notes.is_empty());
    let cur = current(&e.l, &c).unwrap();
    assert_eq!(cur.version.to_string(), "2.80.1");
    let entry = path_entry(&e.l, &c).unwrap();
    assert_eq!(entry, e.l.root.join(r"bin\gh\current\bin"));
    assert!(entry.join("gh.exe").is_file(), "through the junction");
    assert!(
        cur.dir.join(r"bin\workbench-exe.sha256").is_file(),
        "sealed"
    );
    // The package went once the version was checked.
    let pkg = engine::download_path(&e.l, "gh", &cat.releases[1]);
    assert!(!pkg.exists());

    // One version only.
    assert!(matches!(
        e.install(&c, None),
        Err(Error::AlreadyInstalled { .. })
    ));

    let plan = plan_update(&e.l, &c, &cat, None).unwrap().unwrap();
    assert_eq!(plan.replaces.as_ref().unwrap().name, "gh-2.80.1-win-x64");
    install(&e.installer(&e.trash), &c, &plan).unwrap();
    let names: Vec<String> = installed(&e.l, &c).into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["gh-2.81.0-win-x64"]);
    assert!(
        e.trash.dir.join("gh-2.80.1-win-x64").is_dir(),
        "the old one in the Recycle Bin"
    );
    assert!(
        plan_update(&e.l, &c, &cat, None).unwrap().is_none(),
        "already the newest"
    );

    let rm = plan_remove(&e.l, &c).unwrap();
    apply_remove(&e.l, &c, &rm, &e.trash, true).unwrap();
    assert!(installed(&e.l, &c).is_empty());
    assert!(
        fs::symlink_metadata(e.l.root.join(r"bin\gh\current")).is_err(),
        "current went too"
    );
}

#[test]
fn an_update_with_the_old_version_in_use_keeps_it_with_a_note() {
    let e = env("clis-in-use");
    let c = cli(ZIP_IN_BIN);
    fake_gh(&e.fetcher.dir, &["2.81.0", "2.80.1"], &[]);
    e.install(&c, Some("2.80.1")).unwrap();
    let plan = plan_update(&e.l, &c, &e.catalog(&c), None)
        .unwrap()
        .unwrap();
    let out = install(&e.installer(&Refuses), &c, &plan).unwrap();
    assert_eq!(out.notes.len(), 1, "a note, not an error");
    assert_eq!(current(&e.l, &c).unwrap().version.to_string(), "2.81.0");
    assert_eq!(installed(&e.l, &c).len(), 2);

    // The next update starts from the version in use and takes the left
    // folder along: one version again.
    fake_gh(&e.fetcher.dir, &["2.82.0", "2.81.0", "2.80.1"], &[]);
    let plan = plan_update(&e.l, &c, &e.catalog(&c), None)
        .unwrap()
        .unwrap();
    assert_eq!(
        plan.replaces.as_ref().unwrap().version.to_string(),
        "2.81.0"
    );
    assert_eq!(plan.leftovers.len(), 1);
    let out = install(&e.installer(&e.trash), &c, &plan).unwrap();
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    let left: Vec<String> = installed(&e.l, &c).iter().map(|i| i.name.clone()).collect();
    assert_eq!(left, ["gh-2.82.0-win-x64"]);

    // An update leaves the old one again; the removal takes both.
    fake_gh(&e.fetcher.dir, &["2.83.0", "2.82.0"], &[]);
    let plan = plan_update(&e.l, &c, &e.catalog(&c), None)
        .unwrap()
        .unwrap();
    install(&e.installer(&Refuses), &c, &plan).unwrap();
    let rm = plan_remove(&e.l, &c).unwrap();
    assert_eq!(rm.installed.version.to_string(), "2.83.0");
    assert_eq!(rm.leftovers.len(), 1);
    let notes = apply_remove(&e.l, &c, &rm, &e.trash, true).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert!(installed(&e.l, &c).is_empty());
    assert!(fs::symlink_metadata(e.l.root.join(r"bin\gh\current")).is_err());
}

#[test]
fn a_program_without_the_signature_is_never_installed() {
    let e = env("clis-unsigned");
    let c = cli(ZIP_IN_BIN);
    fake_gh(&e.fetcher.dir, &["2.81.0"], &["2.81.0"]);
    let err = e.install(&c, None).unwrap_err();
    assert!(err.to_string().contains("signature"), "{err}");
    assert!(installed(&e.l, &c).is_empty());
    assert!(fs::symlink_metadata(e.l.root.join(r"bin\gh\current")).is_err());
}

#[test]
fn a_changed_download_is_refused() {
    let e = env("clis-digest");
    let c = cli(ZIP_IN_BIN);
    fake_gh(&e.fetcher.dir, &["2.81.0"], &[]);
    let zip = e
        .fetcher
        .dir
        .join(r"cli\cli\releases\download\v2.81.0\gh_2.81.0_windows_amd64.zip");
    write_zip(&zip, &[("bin/gh.exe".into(), b"gh 6.6.6".to_vec())]);
    assert!(matches!(
        e.install(&c, None),
        Err(Error::ChecksumMismatch { .. })
    ));
    assert!(installed(&e.l, &c).is_empty());
}

#[test]
fn a_zip_with_the_program_at_the_top_gets_its_alias() {
    let e = env("clis-fly");
    let c = cli(ZIP_WITH_ALIAS);
    fake_flyctl(&e.fetcher.dir, "0.3.200");
    e.install(&c, None).unwrap();
    let entry = path_entry(&e.l, &c).unwrap();
    assert_eq!(entry, e.l.root.join(r"bin\flyctl\current"));
    assert!(entry.join("flyctl.exe").is_file());
    assert!(entry.join("fly.exe").is_file(), "the hard link");
    assert!(entry.join("wintun.dll").is_file(), "the rest of the zip");
}

#[test]
fn a_loose_program_comes_from_the_stable_lines_with_its_sha256() {
    let e = env("clis-kubectl");
    let c = cli(LOOSE_EXE);
    fake_k8s(&e.fetcher.dir, "1.35.0", &["1.34.3", "1.33.7"], &["1.33.7"]);
    let cat = e.catalog(&c);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["1.35.0", "1.34.3", "1.33.7"]);
    assert_eq!(cat.releases[0].file, "kubectl.exe");
    assert!(matches!(
        e.install(&c, Some("1.33")),
        Err(Error::ChecksumMismatch { .. })
    ));
    e.install(&c, Some("1.34")).unwrap();
    assert!(e.l.root.join(r"bin\kubectl\current\kubectl.exe").is_file());
    // Offline, the cached lines are kept.
    fs::remove_dir_all(&e.fetcher.dir).unwrap();
    let cached = catalog::load(&e.l, &c, &e.fetcher, Refresh::Never).unwrap();
    assert_eq!(cached.releases.len(), 3);
}

#[test]
fn a_detected_cli_is_not_installed() {
    let e = env("clis-detected");
    let aws = find("aws").unwrap();
    let cat = Catalog {
        id: "aws".into(),
        releases: Vec::new(),
        fetched_at: None,
        refresh_error: None,
    };
    assert!(plan_install(&e.l, aws, &cat, None).is_err());
    assert!(catalog::load(&e.l, aws, &e.fetcher, Refresh::Never).is_err());
    assert_eq!(path_entry(&e.l, aws), None);
}

#[test]
fn the_folder_of_a_cli_package_is_its_version() {
    let e = env("clis-plan");
    let c = cli(ZIP_IN_BIN);
    fake_gh(&e.fetcher.dir, &["2.81.0"], &[]);
    let plan: InstallPlan = plan_install(&e.l, &c, &e.catalog(&c), None).unwrap();
    assert_eq!(
        plan.download,
        e.l.downloads_dir()
            .join(r"gh\2.81.0\gh_2.81.0_windows_amd64.zip")
    );
    assert_eq!(plan.dest, e.l.root.join(r"bin\gh\gh-2.81.0-win-x64"));
    assert!(!plan.downloaded);
}

// ------------------------------------------------------------- detection

#[test]
fn variables_are_expanded_and_unknown_ones_leave_the_entry_out() {
    let mut vars = BTreeMap::new();
    vars.insert(
        "LOCALAPPDATA".to_string(),
        r"C:\U\AppData\Local".to_string(),
    );
    assert_eq!(
        expand(r"%LocalAppData%\Programs\x", &vars).as_deref(),
        Some(r"C:\U\AppData\Local\Programs\x")
    );
    assert_eq!(expand(r"%NOPE%\x", &vars), None);
    assert_eq!(expand(r"C:\plain", &vars).as_deref(), Some(r"C:\plain"));
    assert_eq!(expand(r"%broken", &vars), None);
}

fn touch(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

#[test]
fn detection_reads_versions_from_files_and_says_who_installed_it() {
    let t = TestDir::new("clis-detect");
    let l = t.layout();
    let k = TestKey::new("clis-detect");
    let sys_aws = t.path.join(r"sys\Amazon\AWSCLIV2");
    let user_gcloud = t.path.join(r"user\google-cloud-sdk\bin");
    let npm = t.path.join(r"user\npm");
    let alias = t.path.join(r"user\Microsoft\WindowsApps");
    touch(&sys_aws.join("aws.exe"), "aws 2.31.0");
    touch(&user_gcloud.join("gcloud.cmd"), "@echo off");
    touch(&user_gcloud.join(r"..\VERSION"), "590.0.1\n");
    touch(&npm.join("eas.cmd"), "@echo off");
    touch(
        &npm.join(r"node_modules\eas-cli\package.json"),
        r#"{"name":"eas-cli","version":"28.5.0"}"#,
    );
    // An npm global of a Node of Workbench out of the PATH.
    let node = l.node_dir().join(r"node-v24.1.0-win-x64");
    touch(&node.join("vercel.cmd"), "@echo off");
    touch(
        &node.join(r"node_modules\vercel\package.json"),
        r#"{"version":"50.1.0"}"#,
    );
    touch(&alias.join("docker.exe"), "docker 29.1.0");
    k.set_system_path(&sys_aws.display().to_string(), ValueKind::ExpandSz);
    k.set_user_value(
        "WBT_HOME",
        &t.path.join("user").display().to_string(),
        ValueKind::Sz,
    );
    k.set_user_path(
        r"%WBT_HOME%\google-cloud-sdk\bin;%WBT_HOME%\npm;.;%WBT_NOPE%\x;%WBT_HOME%\Microsoft\WindowsApps",
        ValueKind::ExpandSz,
    );
    let (user, system) = (k.user(), k.system());
    let de = DetectEnv {
        layout: &l,
        user: &user,
        system: &system,
        runner: &Fake,
        run_versions: false,
    };
    let one = |id: &str| detect(&de, find(id).unwrap());

    let aws = one("aws");
    assert_eq!(aws.len(), 1);
    assert_eq!(aws[0].origin, Origin::System);
    assert_eq!(aws[0].version, None, "a command does not run on open");
    assert!(aws[0].first && aws[0].on_path);
    let gcloud = one("gcloud");
    assert_eq!(gcloud[0].version.as_deref(), Some("590.0.1"));
    assert_eq!(gcloud[0].origin, Origin::User);
    let eas = one("eas");
    assert_eq!(
        (eas[0].origin, eas[0].version.as_deref()),
        (Origin::Npm, Some("28.5.0"))
    );
    let vercel = one("vercel");
    assert_eq!(vercel.len(), 1);
    assert!(
        !vercel[0].on_path && !vercel[0].first,
        "a global of another Node"
    );
    assert_eq!(vercel[0].version.as_deref(), Some("50.1.0"));
    let docker = one("docker");
    assert_eq!(
        (docker[0].origin, docker[0].version.as_deref()),
        (Origin::Alias, Some("29.1.0"))
    );
    assert!(one("netlify").is_empty());

    // With the version commands allowed, the one without network runs.
    let de = DetectEnv {
        run_versions: true,
        ..de
    };
    assert_eq!(
        detect(&de, find("aws").unwrap())[0].version.as_deref(),
        Some("2.31.0")
    );
}

// --------------------------------------------------------------- account

/// A value shaped like a token, built here so that the source has none.
fn fake(prefix: &str) -> String {
    format!("{prefix}{}12{nl}", "abcdef".repeat(5), nl = "\n")
}

#[test]
fn only_the_identity_is_taken_and_a_token_never() {
    let after = Parse::After {
        prefix: "Logged in to github.com account ".into(),
    };
    let out = format!(
        "Logged in to github.com account someone (keyring)\n  - Token: {}\n",
        fake("gho_")
    );
    assert_eq!(parse(&out, &after).as_deref(), Some("someone (keyring)"));
    // A line with only a token is dropped.
    let line = Parse::Line;
    assert_eq!(parse(&fake("ghp_"), &line), None);
    assert_eq!(parse(&fake("eyJ"), &line), None);
    assert_eq!(
        parse("dev@example.com\n", &line).as_deref(),
        Some("dev@example.com")
    );
    assert_eq!(
        parse("arn:aws:iam::123456789012:user/dev\n", &line).as_deref(),
        Some("arn:aws:iam::123456789012:user/dev")
    );
    let json = Parse::Json {
        pointer: "/user/name".into(),
    };
    assert_eq!(
        parse(
            r#"{"user":{"name":"dev@example.com","token":"sk-123"}}"#,
            &json
        )
        .as_deref(),
        Some("dev@example.com")
    );
    assert!(looks_secret("0123456789abcdef0123456789abcdef"));
    assert!(!looks_secret("dev@example.com"));
}

#[test]
fn a_network_account_waits_for_the_person() {
    let t = TestDir::new("clis-account");
    let exe = t.path.join("gh.exe");
    fs::write(&exe, "gh 2.81.0").unwrap();
    let mut c = cli(ZIP_IN_BIN);
    let v = account(&Fake, &c, Some(&exe), false);
    assert_eq!(v.state, AccountState::SignedIn);
    assert_eq!(v.identity.as_deref(), Some("someone (keyring)"));
    let text = serde_json::to_string(&v).unwrap();
    assert!(!text.contains("gho_"), "the token never leaves");
    c.account.as_mut().unwrap().network = true;
    assert_eq!(
        account(&Fake, &c, Some(&exe), false).state,
        AccountState::NotAsked
    );
    assert_eq!(account(&Fake, &c, None, true).state, AccountState::None);
}
