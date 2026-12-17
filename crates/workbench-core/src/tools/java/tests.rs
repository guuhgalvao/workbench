//! Java (phase 20): the Adoptium catalog, the install, the `current`
//! junction, `JAVA_HOME`, the system PATH, the Diagnostic and the daemons.

use std::fs;
use std::process::{Command, Stdio};

use super::*;
use crate::Error;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress, Tools, check_url};
use crate::integration::{
    ConflictKind, IntegrateOptions, apply_disconnect, apply_integrate, env_vars as all_env_vars,
    plan_disconnect, plan_integrate, system_path_conflicts,
};
use crate::platform::env::{self, ValueKind};
use crate::platform::{junction, pathvar};
use crate::testing::{TestDir, TestKey};
use crate::tools::{
    ToolCatalog, ToolInstaller, discover, install, plan_install, plan_remove, plan_update,
    use_version,
};

struct Env {
    t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

const BUILDS: [(u32, bool, &str); 4] = [
    (8, true, "8.0.514"),
    (17, true, "17.0.21.1"),
    (25, true, "25.0.5.1"),
    (27, false, "27.0.1"),
];

fn setup(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    let server = t.path.join("server");
    crate::testing::fake_adoptium(&server, &BUILDS);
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

    fn catalog(&self) -> ToolCatalog {
        crate::tools::load_catalog(&self.l, Tool::Java, &self.fetcher, Refresh::Always).unwrap()
    }
}

#[test]
fn the_catalog_has_the_newest_build_of_each_line() {
    let e = setup("java-cat");
    let cat = e.catalog();
    crate::testing::assert_package_owner(&cat.releases);
    let v: Vec<(String, Channel)> = cat
        .releases
        .iter()
        .map(|r| (r.version.to_string(), r.channel))
        .collect();
    assert_eq!(
        v,
        [
            ("27.0.1".to_string(), Channel::Current),
            ("25.0.5.1".to_string(), Channel::Lts),
            ("17.0.21.1".to_string(), Channel::Lts),
            ("8.0.514".to_string(), Channel::Release),
        ]
    );
    assert_eq!(cat.releases[2].name, "jdk-17.0.21.1-win-x64");
    assert_eq!(cat.find("17").unwrap().version.to_string(), "17.0.21.1");
    assert_eq!(cat.find("lts").unwrap().version.to_string(), "25.0.5.1");
}

#[test]
fn only_temurin_zips_from_the_allowed_places_are_accepted() {
    // The addresses of the queries pass the allowlist, and only them.
    check_url(AVAILABLE_URL).unwrap();
    check_url(&assets_url(17)).unwrap();
    assert!(check_url("https://api.adoptium.net/v3/binary/latest/17/ga").is_err());
    assert!(check_url("https://api.adoptium.net/v3/info/release_names").is_err());
    assert!(check_url("https://github.com/adoptium/jdk/releases/download/x.zip").is_err());

    let name = "OpenJDK17U-jdk_x64_windows_hotspot_17.0.21.1_2.zip";
    let url = format!(
        "https://github.com/adoptium/temurin17-binaries/releases/download/jdk-17.0.21.1%2B2/{name}"
    );
    check_url(&url).unwrap();
    assert!(is_temurin_zip(17, &url, name));
    assert!(!is_temurin_zip(21, &url, name), "another line");
    for bad in [
        url.replace("temurin17-binaries", "temurin17-extra"),
        url.replace("adoptium/", "someone/"),
        url.replace("jdk_x64", "jre_x64"),
        format!("{url}?x=1"),
    ] {
        assert!(!is_temurin_zip(17, &bad, name), "{bad}");
    }
}

#[test]
fn java_8_and_four_numbers_are_read() {
    let v = |s: &str| parse_java_version(s).map(|v| v.to_string());
    assert_eq!(v("1.8.0_514").as_deref(), Some("8.0.514"));
    assert_eq!(v("17.0.21.1").as_deref(), Some("17.0.21.1"));
    assert_eq!(v("25").as_deref(), Some("25.0.0"));
    assert_eq!(v("21.0.13+100").as_deref(), Some("21.0.13"));
}

#[test]
fn installs_checks_and_switches() {
    let e = setup("java-install");
    let cat = e.catalog();
    let out = install(&e.installer(), &plan_install(&e.l, &cat, "17").unwrap()).unwrap();
    assert_eq!(out.checksum_source, "api.adoptium.net");
    assert_eq!(out.version_output, "17.0.21.1+2");
    let dir = e.l.java_dir().join("jdk-17.0.21.1-win-x64");
    assert!(
        dir.join(r"bin\java.exe").is_file(),
        "the zip folder is flattened"
    );
    install(&e.installer(), &plan_install(&e.l, &cat, "8").unwrap()).unwrap();

    use_version(&e.l, Tool::Java, "17").unwrap();
    assert_eq!(
        junction::read(&e.l.java_current_link()).unwrap(),
        junction::LinkState::Junction(dir.clone())
    );
    // Up to date: nothing to update.
    let found = discover(&e.l, Tool::Java).unwrap();
    let old = found.resolve("17").unwrap().clone();
    assert!(plan_update(&e.l, &cat, &old).unwrap().is_none());
}

#[test]
fn a_wrong_checksum_or_a_bad_jdk_is_refused() {
    let e = setup("java-bad");
    let cat = e.catalog();
    let zip = e.fetcher.dir.join(
        r"adoptium\temurin25-binaries\releases\download\jdk-25.0.5.1%2B2\OpenJDK25U-jdk_x64_windows_hotspot_25_0_5_1_2.zip",
    );
    crate::testing::write_zip(&zip, &crate::testing::java_zip_entries("25.0.5.2"));
    assert!(install(&e.installer(), &plan_install(&e.l, &cat, "25").unwrap()).is_err());
    assert!(!e.l.java_dir().join("jdk-25.0.5.1-win-x64").exists());

    let v = Version::parse_with_update("17.0.21.1").unwrap();
    let check_dir = |name: &str, file: &str, content: &str| -> String {
        let dir = e.t.path.join(name);
        for (rel, data) in crate::testing::java_zip_entries("17.0.21.1") {
            let p = dir.join(rel.split_once('/').unwrap().1.replace('/', "\\"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, data).unwrap();
        }
        fs::write(dir.join(file), content).unwrap();
        check_build(&crate::testing::FakeTool, name, &v, &dir)
            .unwrap_err()
            .to_string()
    };
    let err = check_dir("unsigned", r"bin\java.exe", "java 17.0.21.1 unsigned");
    assert!(err.contains("no valid Authenticode signature"), "{err}");
    let err = check_dir("jre", "release", "IMAGE_TYPE=\"JRE\"");
    assert!(err.contains("IMAGE_TYPE"), "{err}");
    let err = check_dir("other", r"bin\java.exe", "java 17.0.20");
    assert!(err.contains("java -version"), "{err}");
}

#[test]
fn java_home_is_written_only_with_a_jdk_and_a_foreign_one_stays() {
    let e = setup("java-home");
    let k = TestKey::new("java-home");
    let names =
        |l: &Layout| -> Vec<&'static str> { all_env_vars(l).into_iter().map(|(n, _)| n).collect() };
    let read = |name: &str| env::read(&k.user(), name).unwrap().map(|v| v.raw);
    assert!(!names(&e.l).contains(&HOME_VAR));
    crate::testing::fake_java_install(&e.l, "17.0.21.1");
    assert!(names(&e.l).contains(&HOME_VAR));
    k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    k.set_system_path(r"C:\Windows", ValueKind::Sz);
    k.set_user_value("GRADLE_USER_HOME", r"C:\Android\.gradle", ValueKind::Sz);
    let msi = r"C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot\";
    k.set_user_value(HOME_VAR, msi, ValueKind::Sz);

    // A JAVA_HOME of someone else stays, in an integrate and a disconnect.
    let plan = plan_integrate(&e.l, &k.user(), &k.system()).unwrap();
    apply_integrate(&e.l, &plan, &IntegrateOptions::default()).unwrap();
    assert_eq!(read(HOME_VAR).as_deref(), Some(msi));
    let plan = plan_disconnect(&e.l, &k.user()).unwrap();
    apply_disconnect(&e.l, &plan).unwrap();
    assert_eq!(read(HOME_VAR).as_deref(), Some(msi));

    // Replaced only on request; the PATH gets current\bin.
    let plan = plan_integrate(&e.l, &k.user(), &k.system()).unwrap();
    let opts = IntegrateOptions {
        replace: vec![HOME_VAR.to_string()],
        ..Default::default()
    };
    apply_integrate(&e.l, &plan, &opts).unwrap();
    let current = e.l.java_current_link();
    assert_eq!(read(HOME_VAR), Some(current.display().to_string()));
    let path = env::read_path(&k.user()).unwrap();
    assert!(pathvar::position(&path.entries(), &e.l.java_bin()).is_some());

    let plan = plan_disconnect(&e.l, &k.user()).unwrap();
    apply_disconnect(&e.l, &plan).unwrap();
    assert_eq!(read(HOME_VAR), None);
    let path = env::read_path(&k.user()).unwrap();
    assert!(pathvar::position(&path.entries(), &e.l.java_bin()).is_none());
    assert_eq!(
        read("GRADLE_USER_HOME").as_deref(),
        Some(r"C:\Android\.gradle")
    );
}

#[test]
fn the_java_of_the_system_path_is_a_conflict_only_with_a_jdk() {
    let e = setup("java-system");
    let k = TestKey::new("java-system");
    let msi = e.t.path.join(r"Eclipse Adoptium\jdk-17.0.20.101-hotspot");
    fs::create_dir_all(msi.join("bin")).unwrap();
    fs::write(msi.join(r"bin\java.exe"), "java 17.0.20.1").unwrap();
    // As the MSI of this PC writes it: a doubled backslash.
    let entry = format!(r"{}\\bin", msi.display());
    k.set_system_path(&format!(r"{entry};C:\Windows"), ValueKind::ExpandSz);
    let kinds = || -> Vec<(ConflictKind, String)> {
        system_path_conflicts(&e.l, &k.system())
            .unwrap()
            .into_iter()
            .map(|c| (c.kind, c.entry))
            .collect()
    };
    assert!(kinds().is_empty(), "no JDK of Workbench: not a conflict");
    crate::testing::fake_java_install(&e.l, "17.0.21.1");
    assert_eq!(kinds(), [(ConflictKind::Java, entry)]);
    k.set_system_path(&e.l.java_bin().display().to_string(), ValueKind::Sz);
    assert!(kinds().is_empty(), "the one of Workbench");
}

#[test]
fn the_doctor_follows_the_junction_the_path_and_java_home() {
    use crate::doctor::{Check, DoctorEnv, run};
    struct NoProbe;
    impl crate::php::profile::ModuleProbe for NoProbe {
        fn builtins(&self, _: &crate::php::discovery::PhpInstall) -> crate::Result<Vec<String>> {
            Ok(vec![])
        }
    }
    let e = setup("java-doctor");
    let k = TestKey::new("java-doctor");
    k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    k.set_system_path(r"C:\Windows", ValueKind::Sz);
    let go = || -> Vec<&'static str> {
        run(&DoctorEnv {
            layout: &e.l,
            user: k.user(),
            system: k.system(),
            vc: None,
            probe: &NoProbe,
            git_global: None,
        })
        .into_iter()
        .filter(|f| f.check == Check::Java)
        .map(|f| f.code)
        .collect()
    };
    assert!(go().is_empty(), "nothing installed, nothing to say");
    // The options of the JVM matter even without a JDK of Workbench.
    k.set_user_value("JAVA_TOOL_OPTIONS", "-Xmx1g", ValueKind::Sz);
    assert_eq!(go(), ["java-options-set"]);
    k.remove_user_value("JAVA_TOOL_OPTIONS");

    crate::testing::fake_java_install(&e.l, "17.0.21.1");
    let found = go();
    for code in [
        "java-junction-missing",
        "java-path-missing",
        "java-home-missing",
    ] {
        assert!(found.contains(&code), "{code}: {found:?}");
    }
    let plan = plan_integrate(&e.l, &k.user(), &k.system()).unwrap();
    apply_integrate(&e.l, &plan, &IntegrateOptions::default()).unwrap();
    assert!(go().is_empty(), "{:?}", go());

    k.set_user_value(HOME_VAR, r"C:\other-jdk", ValueKind::Sz);
    env::write(
        &k.system(),
        HOME_VAR,
        &env::EnvValue {
            kind: ValueKind::Sz,
            raw: r"C:\Program Files\Eclipse Adoptium\jdk-17\".into(),
        },
    )
    .unwrap();
    let found = go();
    assert!(found.contains(&"java-home-other"), "{found:?}");
    assert!(found.contains(&"java-system-home"), "{found:?}");
}

#[test]
fn a_version_with_a_running_java_is_not_removed() {
    let e = setup("java-running");
    let dir = crate::testing::fake_java_install(&e.l, "17.0.21.1");
    crate::testing::fake_java_install(&e.l, "25.0.5.1");
    use_version(&e.l, Tool::Java, "25").unwrap();
    // A program that waits on its input, under the name of java.exe.
    let comspec = std::env::var("ComSpec").unwrap();
    fs::copy(comspec, dir.join(r"bin\java.exe")).unwrap();
    let mut child = Command::new(dir.join(r"bin\java.exe"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let refused = plan_remove(&e.l, Tool::Java, "17");
    let _ = child.kill();
    let _ = child.wait();
    match refused {
        Err(Error::InUse { pids, .. }) => assert!(pids.contains(&child.id().to_string()), "{pids}"),
        other => panic!("{:?}", other.map(|p| p.name)),
    }
}
