use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
use crate::platform::junction::{self, LinkState};
use crate::testing::{FakeTool, TestDir, fake_node_dist, fake_node_install, fake_pnpm_releases};

struct Env {
    t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    let server = t.path.join("server");
    fake_node_dist(
        &server,
        &[
            ("26.13.1", "Lithium"),
            ("24.22.3", "Krypton"),
            ("24.16.0", "Krypton"),
            ("25.9.0", ""),
            ("16.20.2", "Gallium"),
        ],
    );
    fake_pnpm_releases(&server, &["12.22.0", "12.21.0", "11.28.13"]);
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

    fn catalog(&self, tool: Tool) -> ToolCatalog {
        load_catalog(&self.l, tool, &self.fetcher, Refresh::Always).unwrap()
    }
}

#[test]
fn installs_the_newest_lts_with_npm_in_data() {
    let e = env("tool-install");
    let cat = e.catalog(Tool::Node);
    let plan = plan_install(&e.l, &cat, "lts").unwrap();
    assert_eq!(plan.release.name, "node-v26.13.1-win-x64");
    assert!(!plan.zip_ready);
    let out = install(&e.installer(), &plan).unwrap();
    assert_eq!(out.version_output, "v26.13.1");
    assert_eq!(out.npm.as_deref(), Some("11.13.0"));
    assert_eq!(out.checksum_source, "SHASUMS256.txt");
    assert_eq!(out.final_problem, None);
    let dir = e.l.node_dir().join("node-v26.13.1-win-x64");
    assert!(dir.join("node.exe").is_file(), "the top folder is dropped");
    let rc = fs::read_to_string(dir.join(r"etc\npmrc")).unwrap();
    assert!(rc.contains(&format!("cache={}", e.l.npm_cache().display())));
    assert!(e.l.npm_cache().is_dir());
    // Nothing left in staging; the zip and the manifest entry stay.
    assert!(!e.l.staging_dir().join("node-v26.13.1-win-x64").exists());
    let m = Manifest::load(&e.l).unwrap();
    assert!(m.get(&e.l, &plan.zip).is_some());
    // A second plan for the same version is refused.
    assert!(matches!(
        plan_install(&e.l, &cat, "26"),
        Err(Error::AlreadyInstalled { .. })
    ));
    // The entries: 25 is an old line, not listed.
    let found = discover(&e.l, Tool::Node).unwrap();
    let list = entries(&cat, &e.l, &found, None).unwrap();
    let names: Vec<String> = list.iter().map(|x| x.release.version.to_string()).collect();
    assert_eq!(names, ["26.13.1", "24.22.3", "24.16.0", "16.20.2"]);
    assert!(matches!(
        list[0].state,
        EntryState::Installed { active: false }
    ));
}

#[test]
fn a_wrong_checksum_installs_nothing() {
    let e = env("tool-badsum");
    let shasums = e.fetcher.dir.join(r"dist\v24.22.3\SHASUMS256.txt");
    fs::write(
        &shasums,
        format!("{}  node-v24.22.3-win-x64.zip\n", "1".repeat(64)),
    )
    .unwrap();
    let cat = e.catalog(Tool::Node);
    let plan = plan_install(&e.l, &cat, "24.22.3").unwrap();
    let err = install(&e.installer(), &plan).unwrap_err();
    assert!(matches!(err, Error::ChecksumMismatch { .. }), "{err}");
    assert!(!plan.dest.exists());
}

#[test]
fn a_failed_check_trashes_staging() {
    let e = env("tool-check");
    // A zip whose node.exe says another version.
    let zip = e
        .fetcher
        .dir
        .join(r"dist\v16.20.2\node-v16.20.2-win-x64.zip");
    let mut entries = crate::testing::node_zip_entries("16.20.2", "8.19.4");
    entries[0].1 = b"node 16.20.1".to_vec();
    crate::testing::write_zip(&zip, &entries);
    let sha = download::sha256_file(&zip).unwrap();
    fs::write(
        e.fetcher.dir.join(r"dist\v16.20.2\SHASUMS256.txt"),
        format!("{sha}  node-v16.20.2-win-x64.zip\n"),
    )
    .unwrap();
    let cat = e.catalog(Tool::Node);
    let plan = plan_install(&e.l, &cat, "16").unwrap();
    let err = install(&e.installer(), &plan).unwrap_err();
    assert!(
        err.to_string().contains("version resource is 16.20.1"),
        "{err}"
    );
    assert!(!plan.dest.exists());
    assert!(e.trash.dir.join("node-v16.20.2-win-x64").is_dir());
}

#[test]
fn use_update_and_remove() {
    let e = env("tool-update");
    let ins = e.installer();
    let cat = e.catalog(Tool::Node);
    let planned = plan_install(&e.l, &cat, "24.16.0").unwrap();
    let old = install(&ins, &planned).unwrap();
    // Installed and checked: the package goes, its checksum stays.
    assert!(!planned.zip.exists());
    let manifest = crate::install::download::Manifest::load(&e.l).unwrap();
    assert!(manifest.get(&e.l, &planned.zip).is_some());
    // An own npmrc line of the old version is carried.
    let rc = old.dir.join(r"etc\npmrc");
    let mut text = fs::read_to_string(&rc).unwrap();
    text.push_str("registry=https://r.example/\r\n");
    fs::write(&rc, text).unwrap();
    fs::create_dir_all(old.dir.join(r"node_modules\eas-cli")).unwrap();
    fs::create_dir_all(old.dir.join(r"node_modules\@scope\tool")).unwrap();

    let u = use_version(&e.l, Tool::Node, "24").unwrap();
    assert!(u.switch.created);
    let found = discover(&e.l, Tool::Node).unwrap();
    let from = found.resolve("24").unwrap().clone();
    let plan = plan_update(&e.l, &cat, &from).unwrap().unwrap();
    assert!(plan.active);
    assert_eq!(plan.install.release.version.to_string(), "24.22.3");
    assert_eq!(plan.globals, ["@scope/tool", "eas-cli"]);

    // Removing the active old version without switching is refused first.
    assert!(matches!(
        apply_update(
            &ins,
            &plan,
            UpdateOptions {
                use_new: false,
                remove_old: true
            }
        ),
        Err(Error::ActiveTool { .. })
    ));
    // A package of the old version still there goes with it.
    let old_zip = e.l.downloads_dir().join(r"node\node-v24.16.0-win-x64.zip");
    fs::write(&old_zip, "zip").unwrap();
    let out = apply_update(
        &ins,
        &plan,
        UpdateOptions {
            use_new: true,
            remove_old: true,
        },
    )
    .unwrap();
    assert!(out.switched && out.old_removed);
    assert!(!old_zip.exists());
    let new_rc = fs::read_to_string(out.install.dir.join(r"etc\npmrc")).unwrap();
    assert!(new_rc.contains("registry=https://r.example/"));
    assert!(!old.dir.exists());
    assert!(e.trash.dir.join("node-v24.16.0-win-x64").is_dir());
    match junction::read(&e.l.node_current_link()).unwrap() {
        LinkState::Junction(t) => assert!(t.ends_with("node-v24.22.3-win-x64")),
        other => panic!("{other:?}"),
    }

    // Remove: with another version, the active one is refused.
    fake_node_install(&e.l, "16.20.2", &[]);
    assert!(matches!(
        plan_remove(&e.l, Tool::Node, "24"),
        Err(Error::ActiveTool { .. })
    ));
    // A package kept from before shows in the plan.
    let kept = e.l.downloads_dir().join(r"node\node-v16.20.2-win-x64.zip");
    fs::write(&kept, "zip").unwrap();
    let p = plan_remove(&e.l, Tool::Node, "16").unwrap();
    assert!(!p.only_build);
    assert_eq!(p.package_bytes, 3);
    apply_remove(&e.l, Tool::Node, &p, &e.trash).unwrap();
    assert!(!p.dir.exists());
    // The only version left goes, and `current` with it (Node is optional).
    let p = plan_remove(&e.l, Tool::Node, "24").unwrap();
    assert!(p.only_build);
    apply_remove(&e.l, Tool::Node, &p, &e.trash).unwrap();
    assert!(!p.dir.exists());
    assert_eq!(
        junction::read(&e.l.node_current_link()).unwrap(),
        LinkState::Missing
    );
    assert!(matches!(
        plan_remove(&e.l, Tool::Node, "20"),
        Err(Error::ToolVersionNotFound { .. })
    ));
}

#[test]
fn pnpm_install_and_switch() {
    let e = env("tool-pnpm");
    let ins = e.installer();
    let cat = e.catalog(Tool::Pnpm);
    assert_eq!(cat.releases.len(), 3);
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    assert_eq!(plan.release.name, "pnpm-12.22.0-win-x64");
    assert_eq!(
        plan.zip,
        e.l.downloads_dir().join(r"pnpm\12.22.0\pnpm-win32-x64.zip")
    );
    let out = install(&ins, &plan).unwrap();
    assert_eq!(out.version_output, "12.22.0");
    assert_eq!(out.checksum_source, "github");
    install(&ins, &plan_install(&e.l, &cat, "11").unwrap()).unwrap();
    use_version(&e.l, Tool::Pnpm, "11").unwrap();
    let found = discover(&e.l, Tool::Pnpm).unwrap();
    let a = active(&e.l, &found).unwrap();
    assert_eq!(a.install().unwrap().version.to_string(), "11.28.13");
    let up = plan_update(&e.l, &cat, found.resolve("12").unwrap()).unwrap();
    assert!(up.is_none(), "12.22.0 is the newest 12");
}

#[test]
fn python_installs_from_the_sums_with_lines_and_pep514() {
    let e = env("tool-python");
    // The newest tag has no SHA256SUMS yet: the one before is used.
    crate::testing::fake_python_releases(
        &e.fetcher.dir,
        &["20261202", "20261201"],
        "20261201",
        &["3.13.18", "3.12.16"],
    );
    let ins = e.installer();
    let cat = e.catalog(Tool::Python);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["3.13.18", "3.12.16"]);
    let plan = plan_install(&e.l, &cat, "3.13").unwrap();
    assert_eq!(plan.release.name, "python-3.13.18-win-x64");
    assert!(plan.zip.to_string_lossy().ends_with(
        r"python\20261201\cpython-3.13.18+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
    ));
    let out = install(&ins, &plan).unwrap();
    assert_eq!(out.final_problem, None);
    assert_eq!(out.checksum_source, "SHA256SUMS");
    assert_eq!(out.version_output, "Python 3.13.18");
    assert_eq!(out.npm.as_deref(), Some("pip 25.0.1"));
    let dir = e.l.python_dir().join("python-3.13.18-win-x64");
    assert!(
        dir.join("python.exe").is_file(),
        "the top folder is dropped"
    );
    assert!(dir.join("python3.exe").is_file());
    let launcher = fs::read_to_string(dir.join(r"Scripts\pip.exe")).unwrap();
    assert!(
        launcher.ends_with(r"bin\python\3.13\python.exe"),
        "{launcher}"
    );
    assert!(dir.join(r"Scripts\pip3.13.exe").is_file());
    // The line junction and its PEP 514 key.
    let line = e.l.python_dir().join("3.13");
    assert_eq!(
        junction::read(&line).unwrap(),
        LinkState::Junction(dir.clone())
    );
    let keys = crate::tools::pep514::read(&e.l).unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(
        (keys[0].tag.as_str(), keys[0].version.as_str()),
        ("3.13", "3.13.18")
    );
    assert_eq!(keys[0].install_path, line);
    // A second line, made active; the line junctions are not versions.
    install(&ins, &plan_install(&e.l, &cat, "3.12").unwrap()).unwrap();
    use_version(&e.l, Tool::Python, "3.12").unwrap();
    let found = discover(&e.l, Tool::Python).unwrap();
    assert_eq!(
        found.installs.len(),
        2,
        "the line junctions are not versions"
    );
    assert_eq!(crate::tools::pep514::read(&e.l).unwrap().len(), 2);
    // Removing the only 3.13: its key goes, the junction stays (dangling).
    let rm = plan_remove(&e.l, Tool::Python, "3.13").unwrap();
    apply_remove(&e.l, Tool::Python, &rm, &e.trash).unwrap();
    let keys = crate::tools::pep514::read(&e.l).unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].tag, "3.12");
    assert!(matches!(
        junction::read(&line).unwrap(),
        LinkState::Dangling(_)
    ));
    crate::tools::pep514::clear(&e.l).unwrap();
}

#[test]
fn a_python_patch_update_moves_the_line_junction() {
    let e = env("tool-python-update");
    let ins = e.installer();
    let server = &e.fetcher.dir;
    crate::testing::fake_python_releases(server, &["20261124"], "20261124", &["3.13.17"]);
    let cat = e.catalog(Tool::Python);
    install(&ins, &plan_install(&e.l, &cat, "3.13").unwrap()).unwrap();
    use_version(&e.l, Tool::Python, "3.13").unwrap();
    crate::testing::fake_python_releases(
        server,
        &["20261201", "20261124"],
        "20261201",
        &["3.13.18"],
    );
    let cat = e.catalog(Tool::Python);
    let found = discover(&e.l, Tool::Python).unwrap();
    let up = plan_update(&e.l, &cat, found.resolve("3.13").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(up.install.release.name, "python-3.13.18-win-x64");
    let out = apply_update(
        &ins,
        &up,
        UpdateOptions {
            use_new: true,
            remove_old: true,
        },
    )
    .unwrap();
    assert!(out.old_removed, "{:?}", out.remove_problem);
    let line = e.l.python_dir().join("3.13");
    assert_eq!(
        junction::read(&line).unwrap(),
        LinkState::Junction(e.l.python_dir().join("python-3.13.18-win-x64"))
    );
    assert_eq!(
        crate::tools::pep514::read(&e.l).unwrap()[0].version,
        "3.13.18"
    );
    crate::tools::pep514::clear(&e.l).unwrap();
}

#[test]
fn a_wrong_python_checksum_installs_nothing() {
    let e = env("tool-python-bad");
    crate::testing::fake_python_releases(&e.fetcher.dir, &["20261201"], "20261201", &["3.13.18"]);
    let cat = e.catalog(Tool::Python);
    let plan = plan_install(&e.l, &cat, "3.13").unwrap();
    // Another archive under the same name.
    let served = e.fetcher.dir.join(format!(
        r"astral-sh\python-build-standalone\releases\download\20261201\cpython-3.13.18%2B20261201-{}",
        crate::tools::python::FLAVOR
    ));
    crate::testing::write_tar_gz(&served, &crate::testing::python_entries("3.13.17"));
    assert!(install(&e.installer(), &plan).is_err());
    assert!(!e.l.python_dir().join("python-3.13.18-win-x64").exists());
    assert!(crate::tools::pep514::read(&e.l).unwrap().is_empty());
}

#[test]
fn uv_installs_from_the_github_digest() {
    let e = env("tool-uv");
    crate::testing::fake_uv_releases(&e.fetcher.dir, &["0.13.12", "0.13.11"]);
    let cat = e.catalog(Tool::Uv);
    assert_eq!(cat.releases.len(), 2);
    let out = install(&e.installer(), &plan_install(&e.l, &cat, "latest").unwrap()).unwrap();
    assert_eq!(out.checksum_source, "github");
    assert!(out.version_output.starts_with("uv 0.13.12 "));
    assert!(e.l.uv_dir().join(r"uv-0.13.12-win-x64\uvx.exe").is_file());
}

#[test]
fn postgres_installs_with_the_published_sha256_and_without_pgadmin() {
    let e = env("tool-postgres");
    crate::testing::fake_postgres_server(&e.fetcher.dir, &["19.0-2", "18.7-2", "18.5-1"]);
    let ins = e.installer();
    let cat = e.catalog(Tool::Postgres);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["19.0", "18.7", "18.5"]);
    let plan = plan_install(&e.l, &cat, "18").unwrap();
    assert_eq!(plan.release.name, "postgresql-18.7-windows-x64");
    let out = install(&ins, &plan).unwrap();
    assert_eq!(out.checksum_source, crate::tools::postgres::SHA_SOURCE);
    assert_eq!(out.version_output, "postgres (PostgreSQL) 18.7");
    assert!(out.dir.join(r"bin\psql.exe").is_file(), "pgsql dropped");
    assert!(out.dir.join(r"lib\plpgsql.dll").is_file());
    assert!(!out.dir.join("pgAdmin 4").exists(), "not extracted");
    assert!(!out.dir.join("doc").exists(), "not extracted");
    // The .sha256 is cached and shown in the catalog afterwards.
    let cat = e.catalog(Tool::Postgres);
    assert_eq!(
        cat.find("18.7").unwrap().sha256.as_deref(),
        Some(out.sha256.as_str())
    );
    // An update stays in 18: 18.5 -> 18.7, never 19.
    install(&ins, &plan_install(&e.l, &cat, "18.5").unwrap()).unwrap();
    let found = discover(&e.l, Tool::Postgres).unwrap();
    let old = found.resolve("18.5").unwrap().clone();
    assert!(
        plan_update(&e.l, &cat, &old).unwrap().is_none(),
        "18.7 is there"
    );

    // A wrong .sha256: nothing installed.
    let sha = e
        .fetcher
        .dir
        .join(r"postgresql\postgresql-19.0-2-windows-x64-binaries.zip.sha256");
    fs::write(
        &sha,
        format!(
            "{}  postgresql-19.0-2-windows-x64-binaries.zip\n",
            "0".repeat(64)
        ),
    )
    .unwrap();
    let err = install(&ins, &plan_install(&e.l, &cat, "19").unwrap()).unwrap_err();
    assert!(matches!(err, Error::ChecksumMismatch { .. }), "{err}");
    assert!(
        !e.l.postgres_dir()
            .join("postgresql-19.0-windows-x64")
            .exists()
    );
}

#[test]
fn mysql_and_mailpit_install_with_their_checksums() {
    let e = env("tool-services");
    crate::testing::fake_mysql_server(&e.fetcher.dir, &["8.4.13.1", "8.4.13", "8.4.3"]);
    crate::testing::fake_mailpit_releases(&e.fetcher.dir, &["1.34.0", "1.33.1"]);
    let ins = e.installer();

    let cat = e.catalog(Tool::Mysql);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["8.4.13.1", "8.4.13", "8.4.3"], "tags; -fc40 left out");
    assert!(
        cat.releases.iter().all(|r| r.md5.is_none()),
        "read on install"
    );
    let plan = plan_install(&e.l, &cat, "8.4").unwrap();
    assert_eq!(plan.release.name, "mysql-8.4.13.1-winx64");
    assert_eq!(
        plan.zip,
        e.l.downloads_dir()
            .join(r"mysql\8.4.13.1\mysql-8.4.13.1-winx64.zip")
    );
    let out = install(&ins, &plan).unwrap();
    assert_eq!(out.checksum_source, crate::tools::mysql::MD5_SOURCE);
    assert!(
        out.version_output.contains("Ver 8.4.13 "),
        "{}",
        out.version_output
    );
    assert!(
        out.dir.join(r"bin\mysqld.exe").is_file(),
        "top folder dropped"
    );
    let m = Manifest::load(&e.l).unwrap();
    let entry = m.get(&e.l, &plan.zip).unwrap();
    assert_eq!(entry.sha256, out.sha256);
    assert_eq!(
        entry.url,
        "https://cdn.mysql.com/Downloads/MySQL-8.4/mysql-8.4.13.1-winx64.zip"
    );

    // An archived version: not in the current folder of the CDN, so its
    // .md5 and its zip come from the archives; both are cached.
    let out = install(&ins, &plan_install(&e.l, &cat, "8.4.3").unwrap()).unwrap();
    assert_eq!(out.checksum_source, crate::tools::mysql::MD5_SOURCE);
    let cat = e.catalog(Tool::Mysql);
    let r = cat.find("8.4.3").unwrap();
    assert!(r.md5.is_some());
    assert_eq!(
        r.url,
        "https://cdn.mysql.com/archives/mysql-8.4/mysql-8.4.3-winx64.zip"
    );
    let found = discover(&e.l, Tool::Mysql).unwrap();
    let names: Vec<&str> = found.installs.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["mysql-8.4.13.1-winx64", "mysql-8.4.3-winx64"]);
    assert_eq!(found.resolve("8.4.13.1").unwrap().version.update, 1);

    // A wrong .md5 on the CDN: nothing installed, the zip kept as .bad.
    let md5_file = e
        .fetcher
        .dir
        .join(r"archives\mysql-8.4\mysql-8.4.13-winx64.zip.md5");
    fs::write(
        &md5_file,
        format!("{}  mysql-8.4.13-winx64.zip\n", "0".repeat(32)),
    )
    .unwrap();
    let err = install(&ins, &plan_install(&e.l, &cat, "8.4.13").unwrap()).unwrap_err();
    assert!(matches!(err, Error::Md5Mismatch { .. }), "{err}");
    assert!(!e.l.mysql_dir().join("mysql-8.4.13-winx64").exists());

    // A tag without a Windows zip on the CDN is not installable.
    let mut ghost = cat.releases[0].clone();
    ghost.version = Version::parse_with_update("8.4.99").unwrap();
    ghost.name = "mysql-8.4.99-winx64".into();
    assert!(matches!(
        crate::tools::mysql::resolve_source(&e.l, &e.fetcher, &ghost),
        Err(Error::NoChecksum { .. })
    ));

    // Mailpit: the digest of the GitHub asset, mailpit.exe at the root.
    let cat = e.catalog(Tool::Mailpit);
    assert_eq!(cat.releases.len(), 2);
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    assert_eq!(plan.release.name, "mailpit-1.34.0-win-x64");
    let out = install(&ins, &plan).unwrap();
    assert_eq!(out.version_output, "v1.34.0");
    assert_eq!(out.checksum_source, "github");
    assert!(out.dir.join("mailpit.exe").is_file());
    use_version(&e.l, Tool::Mailpit, "1.34").unwrap();
    assert!(e.l.mailpit_current_link().join("mailpit.exe").is_file());
}

#[test]
fn nginx_installs_the_stable_line_with_the_hash_of_the_first_download() {
    let e = env("tool-nginx");
    crate::testing::fake_nginx_server(&e.fetcher.dir, &["1.31.10", "1.30.8", "1.30.1"]);
    let ins = e.installer();
    let cat = e.catalog(Tool::Nginx);
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    assert_eq!(
        plan.release.name, "nginx-1.30.8",
        "latest is the newest stable"
    );
    let out = install(&ins, &plan).unwrap();
    assert_eq!(out.version_output, "nginx version: nginx/1.30.8");
    assert_eq!(out.checksum_source, download::TOFU_SOURCE);
    assert!(out.dir.join("nginx.exe").is_file(), "top folder dropped");
    assert!(out.dir.join(r"conf\mime.types").is_file());
    let m = Manifest::load(&e.l).unwrap();
    assert_eq!(m.get(&e.l, &plan.zip).unwrap().sha256, out.sha256);

    // An update stays in the line: 1.30.1 -> 1.30.8, never 1.31.
    let old = install(&ins, &plan_install(&e.l, &cat, "1.30.1").unwrap()).unwrap();
    use_version(&e.l, Tool::Nginx, "1.30.1").unwrap();
    let found = discover(&e.l, Tool::Nginx).unwrap();
    let from = found.find_by_dir(&old.dir).unwrap();
    assert!(
        plan_update(&e.l, &cat, from).unwrap().is_none(),
        "1.30.8 is installed"
    );
    assert!(e.l.nginx_current_link().join("nginx.exe").is_file());

    // A zip that is not the size of the listing is refused.
    let zip = e.fetcher.dir.join(r"download\nginx-1.31.10.zip");
    let mut data = fs::read(&zip).unwrap();
    data.extend_from_slice(b"tail");
    fs::write(&zip, data).unwrap();
    let err = install(&ins, &plan_install(&e.l, &cat, "1.31").unwrap()).unwrap_err();
    assert!(err.to_string().contains("listing"), "{err}");
    assert!(!e.l.nginx_dir().join("nginx-1.31.10").exists());
}

#[test]
fn cloudflared_installs_the_program_with_its_digest_and_signature() {
    let e = env("tool-cloudflared");
    crate::testing::fake_cloudflared_releases(
        &e.fetcher.dir,
        &["2026.11.2", "2026.10.0", "2025.12.1"],
    );
    let ins = e.installer();
    let cat = e.catalog(Tool::Cloudflared);
    let v: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["2026.11.2", "2026.10.0", "2025.12.1"]);

    let plan = plan_install(&e.l, &cat, "2025").unwrap();
    assert_eq!(plan.release.name, "cloudflared-2025.12.1-win-x64");
    let out = install(&ins, &plan).unwrap();
    assert_eq!(out.checksum_source, "github");
    assert!(
        out.version_output.contains("version 2025.12.1"),
        "{}",
        out.version_output
    );
    assert!(out.dir.join("cloudflared.exe").is_file());
    assert_eq!(
        plan.zip,
        e.l.downloads_dir()
            .join(r"cloudflared\2025.12.1\cloudflared-windows-amd64.exe")
    );
    // Not in the PATH, and the first install is not active by itself.
    assert_eq!(Tool::Cloudflared.path_entry(&e.l), None);
    assert_eq!(
        crate::tools::cloudflared::exe(&e.l).unwrap().unwrap(),
        out.dir.join("cloudflared.exe")
    );

    // One line: the update goes from 2025 to 2026.
    let found = discover(&e.l, Tool::Cloudflared).unwrap();
    let up = plan_update(&e.l, &cat, &found.installs[0])
        .unwrap()
        .expect("newer");
    assert_eq!(up.install.release.name, "cloudflared-2026.11.2-win-x64");

    // A program without the signature of Cloudflare is refused.
    let unsigned = e
        .fetcher
        .dir
        .join(r"cloudflare\cloudflared\releases\download\2026.10.0\cloudflared-windows-amd64.exe");
    fs::write(&unsigned, "cloudflared 2026.10.0 unsigned").unwrap();
    crate::testing::fake_cloudflared_releases(&e.fetcher.dir, &[]);
    let text =
        fs::read_to_string(e.fetcher.dir.join(r"repos\cloudflare\cloudflared\releases")).unwrap();
    assert_eq!(text, "[]");
    let sha = crate::install::download::sha256_file(&unsigned).unwrap();
    let mut r = cat.find("2026.10.0").unwrap().clone();
    r.sha256 = Some(sha);
    r.size = Some(fs::metadata(&unsigned).unwrap().len());
    let err = install(&ins, &plan_release(&e.l, r).unwrap()).unwrap_err();
    assert!(err.to_string().contains("Authenticode"), "{err}");
    assert!(
        !Tool::Cloudflared
            .dir(&e.l)
            .join("cloudflared-2026.10.0-win-x64")
            .exists()
    );

    use_version(&e.l, Tool::Cloudflared, "2025").unwrap();
    assert!(
        Tool::Cloudflared
            .current_link(&e.l)
            .join("cloudflared.exe")
            .is_file()
    );
}

#[test]
fn the_catalog_works_offline_from_the_cache() {
    let e = env("tool-offline");
    e.catalog(Tool::Node);
    let offline = DirFetcher {
        dir: e.t.path.join("nothing"),
    };
    let c = load_catalog(&e.l, Tool::Node, &offline, Refresh::Always).unwrap();
    assert_eq!(c.releases.len(), 5);
    assert!(c.refresh_error.is_some());
    let none = load_catalog(
        &Layout::new(e.t.path.join("other")),
        Tool::Node,
        &offline,
        Refresh::Never,
    )
    .unwrap();
    assert!(none.releases.is_empty() && none.fetched_at.is_none());
}
