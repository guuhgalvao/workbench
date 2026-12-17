use std::path::PathBuf;

use super::*;
use crate::platform::env::ValueKind;
use crate::testing::{TestDir, TestKey, fake_nginx_install};

struct Probe;
impl ModuleProbe for Probe {
    fn builtins(&self, _: &crate::php::discovery::PhpInstall) -> crate::Result<Vec<String>> {
        Ok(Vec::new())
    }
}

struct World {
    t: TestDir,
    l: Layout,
    k: TestKey,
}

fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = t.layout();
    let k = TestKey::new(tag);
    k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    k.set_system_path(r"C:\Windows\System32", ValueKind::Sz);
    World { t, l, k }
}

impl World {
    fn env(&self) -> DoctorEnv<'_> {
        DoctorEnv {
            layout: &self.l,
            user: self.k.user(),
            system: self.k.system(),
            vc: None,
            probe: &Probe,
            git_global: None,
        }
    }

    fn scan(&self, host: &FileHost) -> Vec<Finding> {
        scan(&self.env(), host)
    }
}

fn service(name: &str, running: bool, automatic: bool, pid: Option<u32>) -> FileService {
    FileService {
        name: name.into(),
        display: format!("{name} display"),
        running,
        automatic,
        pid,
    }
}

fn owner(port: u16, pid: u32, exe: &str) -> PortOwner {
    PortOwner {
        port,
        addr: format!("0.0.0.0:{port}"),
        pid,
        name: PathBuf::from(exe)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "System".into()),
        exe: (!exe.is_empty()).then(|| exe.to_string()),
    }
}

fn find<'a>(f: &'a [Finding], code: &str) -> Vec<&'a Finding> {
    f.iter().filter(|f| f.code == code).collect()
}

#[test]
fn competing_services() {
    let w = world("conf-svc");
    let host = FileHost {
        services: vec![
            service("W3SVC", true, true, Some(10)),
            service("MySQL80", false, true, None),
            service("Apache2.4", false, false, None),
            service("postgresql-x64-17", true, true, Some(11)),
            service("Spooler", true, true, Some(12)),
        ],
        ..Default::default()
    };
    let f = w.scan(&host);
    let s = find(&f, "conflict-windows-service");
    let got: Vec<(&str, Severity)> = s
        .iter()
        .map(|f| (f.subject.as_deref().unwrap(), f.severity))
        .collect();
    assert_eq!(
        got,
        [
            ("W3SVC", Severity::Warning),
            ("MySQL80", Severity::Warning),
            ("Apache2.4", Severity::Info),
        ],
        "{f:#?}"
    );
    assert!(
        s[0].hint
            .as_deref()
            .unwrap()
            .contains("windows-service --service W3SVC")
    );
    assert_eq!(s[2].hint, None);
    assert!(s.iter().all(|f| f.check == Check::Conflicts));
    let listed: Vec<String> = external_services(&host)
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(
        listed,
        ["postgresql-x64-17", "W3SVC", "MySQL80", "Apache2.4"]
    );
}

#[test]
fn laragon_running_and_starting() {
    let w = world("conf-laragon");
    let mut host = FileHost {
        processes: vec![FileProcess {
            pid: 42,
            exe: PathBuf::from(r"C:\laragon\laragon.exe"),
        }],
        startup: vec![("Laragon".into(), r#""C:\laragon\laragon.exe""#.into())],
        ..Default::default()
    };
    let f = w.scan(&host);
    assert_eq!(find(&f, "conflict-laragon-running").len(), 1, "{f:#?}");
    assert_eq!(find(&f, "conflict-laragon-autostart").len(), 1);
    host.processes.clear();
    host.startup.clear();
    assert!(
        w.scan(&host)
            .iter()
            .all(|f| !f.code.starts_with("conflict-"))
    );
}

#[test]
fn package_managers() {
    let w = world("conf-pm");
    let choco = w.t.path.join(r"ProgramData\chocolatey\bin");
    std::fs::create_dir_all(&choco).unwrap();
    std::fs::write(choco.join("php.exe"), b"").unwrap();
    w.k.set_system_path(&choco.to_string_lossy(), ValueKind::Sz);
    w.k.set_user_value("SCOOP", r"C:\Users\x\scoop", ValueKind::Sz);
    let f = w.scan(&FileHost::default());
    let c = find(&f, "conflict-chocolatey");
    assert_eq!(c.len(), 1, "{f:#?}");
    assert_eq!(c[0].severity, Severity::Warning);
    assert!(c[0].message.contains("php.exe"));
    let s = find(&f, "conflict-scoop");
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].severity, Severity::Info);
}

#[test]
fn reserved_port_of_an_installed_tool() {
    let w = world("conf-port");
    let mut host = FileHost {
        reserved: vec![80, 443],
        ..Default::default()
    };
    // Nothing installed: nothing to report.
    assert!(find(&w.scan(&host), "conflict-port-reserved").is_empty());
    fake_nginx_install(&w.l, "1.30.5");
    let f = w.scan(&host);
    let ports: Vec<&str> = find(&f, "conflict-port-reserved")
        .iter()
        .map(|f| f.subject.as_deref().unwrap())
        .collect();
    assert_eq!(ports, ["80", "443"], "{f:#?}");
    // A port somebody listens on is a port conflict, not a reserved one.
    host.ports.push(owner(80, 4, ""));
    let f = w.scan(&host);
    assert_eq!(find(&f, "conflict-port-reserved").len(), 1);
    let busy = find(&f, "web-port-conflict");
    assert_eq!(busy.len(), 1, "{f:#?}");
    assert!(busy[0].hint.as_deref().unwrap().contains("http.sys"));
}

#[test]
fn owners_of_the_ports() {
    let services = [WinService {
        name: "MySQL80".into(),
        display: "MySQL80".into(),
        running: true,
        pid: Some(7),
        automatic: true,
    }];
    let cases = [
        (
            owner(80, 9, r"C:\Program Files\Docker\com.docker.backend.exe"),
            OwnerKind::Docker,
        ),
        (owner(80, 4, ""), OwnerKind::HttpSys),
        (
            owner(80, 8, r"C:\laragon\bin\nginx\nginx.exe"),
            OwnerKind::Laragon,
        ),
        (
            owner(3306, 7, r"C:\mysql\bin\mysqld.exe"),
            OwnerKind::Service("MySQL80".into()),
        ),
        (owner(3306, 6, r"C:\x\y.exe"), OwnerKind::Other),
    ];
    for (o, want) in cases {
        assert_eq!(classify(&o, &services), want, "{o}");
    }
}

#[test]
fn shadowed_commands_of_installed_tools() {
    let w = world("conf-shadow");
    let other = w.t.path.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("pnpm.exe"), b"").unwrap();
    w.k.set_system_path(&other.to_string_lossy(), ValueKind::Sz);
    let host = FileHost::default();
    // Not installed: nothing to say.
    assert!(find(&w.scan(&host), "conflict-path-shadowed").is_empty());
    let version = w.l.root.join(r"bin\pnpm\pnpm-10.12.1-win-x64");
    std::fs::create_dir_all(&version).unwrap();
    std::fs::write(version.join("pnpm.exe"), b"").unwrap();
    // Installed but not in the user PATH: the integration is what is missing.
    assert!(find(&w.scan(&host), "conflict-path-shadowed").is_empty());
    w.k.set_user_path(
        &Tool::Pnpm.current_link(&w.l).to_string_lossy(),
        ValueKind::Sz,
    );
    let f = w.scan(&host);
    let s = find(&f, "conflict-path-shadowed");
    assert_eq!(s.len(), 1, "{f:#?}");
    assert_eq!(s[0].severity, Severity::Warning);
}

#[test]
fn the_scan_only_keeps_conflicts_and_the_report_adds_them() {
    let w = world("conf-scan");
    let host = FileHost {
        services: vec![service("nginx", true, true, Some(5))],
        ..Default::default()
    };
    let f = w.scan(&host);
    assert!(f.iter().all(|f| is_conflict(f.code)), "{f:#?}");
    let full = report_with(&w.env(), &host);
    let group = full.iter().find(|s| s.check == Check::Conflicts).unwrap();
    assert_eq!(group.findings.len(), 1);
    assert_eq!(group.state, CheckState::Warning);
    let plain = report(&w.env());
    let group = plain.iter().find(|s| s.check == Check::Conflicts).unwrap();
    assert!(group.findings.is_empty());
}

#[test]
fn a_fake_root_reads_the_file_and_never_the_machine() {
    let w = world("conf-file");
    std::fs::create_dir_all(w.l.tmp_dir()).unwrap();
    std::fs::write(
        w.l.tmp_dir().join("conflicts.json"),
        "\u{feff}{\"services\":[{\"name\":\"W3SVC\",\"display\":\"x\",\"running\":true}]}",
    )
    .unwrap();
    let host = host_for(&w.l, w.k.user());
    assert_eq!(host.services().len(), 1);
    assert!(host.processes("explorer.exe").is_empty());
    std::fs::write(w.l.tmp_dir().join("conflicts.json"), "{ broken").unwrap();
    let host = host_for(&w.l, w.k.user());
    assert!(host.services().is_empty());
}
