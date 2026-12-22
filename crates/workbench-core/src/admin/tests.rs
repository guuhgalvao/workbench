use std::fs;
use std::path::Path;
use std::process::Command;

use super::*;
use crate::platform::env::{self, EnvValue, ValueKind};
use crate::testing::{TestDir, TestKey};

/// Runs Windows PowerShell 5.1 on a script file (no profile, no policy).
fn run(script: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(script)
        .args(args)
        .output()
        .expect("run powershell");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn the_ids_and_files_are_unique() {
    let mut ids: Vec<_> = SCRIPTS.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), SCRIPTS.len());
    let mut files: Vec<_> = SCRIPTS.iter().map(|s| s.file).collect();
    files.sort_unstable();
    files.dedup();
    assert_eq!(files.len(), SCRIPTS.len());
    assert_eq!(script("hosts").unwrap().file, "hosts-ADMIN.ps1");
    assert!(script("nope").is_none());
}

#[test]
fn every_script_is_ascii_standalone_and_has_the_three_modes() {
    for s in SCRIPTS {
        assert!(s.text.is_ascii(), "{} is not ASCII", s.file);
        assert!(
            !s.text.contains("PSScriptRoot"),
            "{} reads a file next to it",
            s.file
        );
        assert!(
            s.text.contains("[switch]$Apply"),
            "{} has no -Apply",
            s.file
        );
        assert!(s.text.contains("$Undo"), "{} has no -Undo", s.file);
        assert!(s.text.len() < 40_000, "{}", s.file);
    }
}

#[test]
fn every_script_parses_in_windows_powershell() {
    let t = TestDir::new("admin-parse");
    let checker = t.path.join("parse.ps1");
    fs::write(
        &checker,
        "param([string]$Path)\r\n$e = $null; $tk = $null\r\n\
         [void][System.Management.Automation.Language.Parser]::ParseInput([IO.File]::ReadAllText($Path), [ref]$tk, [ref]$e)\r\n\
         if ($e.Count -gt 0) { $e | ForEach-Object { $_.Message }; exit 1 }\r\n",
    )
    .unwrap();
    for s in SCRIPTS {
        // Written with LF and with CRLF: both must parse (the CI checkout
        // may turn one into the other).
        for (tag, text) in [
            ("lf", s.text.replace("\r\n", "\n")),
            ("crlf", s.text.replace("\r\n", "\n").replace('\n', "\r\n")),
        ] {
            let f = t.path.join(format!("{tag}-{}", s.file));
            fs::write(&f, text).unwrap();
            let (code, out) = run(&checker, &[f.to_str().unwrap()]);
            assert_eq!(code, 0, "{} ({tag}): {out}", s.file);
        }
    }
}

#[test]
fn the_php_script_removes_only_system_php_and_undoes() {
    let t = TestDir::new("admin-php");
    let key = TestKey::new("admin-php");
    // A root with a PHP of Workbench, and a PHP of the system.
    let root = t.path.join("wb");
    fs::create_dir_all(root.join(r"bin\php\php-8.3.0-nts-Win32-vs16-x64")).unwrap();
    fs::write(
        root.join(r"bin\php\php-8.3.0-nts-Win32-vs16-x64\php.exe"),
        b"",
    )
    .unwrap();
    let sys_php = t.path.join("sysphp");
    fs::create_dir_all(&sys_php).unwrap();
    fs::write(sys_php.join("php.exe"), b"").unwrap();
    let before = format!(r"{};C:\Windows;%SystemRoot%\system32", sys_php.display());
    env::write(
        &key.system(),
        "Path",
        &EnvValue {
            kind: ValueKind::ExpandSz,
            raw: before.clone(),
        },
    )
    .unwrap();
    let file = t.path.join("system-path-php-ADMIN.ps1");
    fs::write(&file, script("system-path-php").unwrap().text).unwrap();
    let tk = key.system().subkey;
    let root_s = root.to_str().unwrap();

    // Simulation: shows the plan, writes nothing.
    let (code, out) = run(&file, &["-TestKey", &tk, "-Root", root_s]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("[-]"), "{out}");
    assert_eq!(
        env::read(&key.system(), "Path").unwrap().unwrap().raw,
        before
    );

    // Apply: only the PHP entry goes; the kind and %VARS% stay.
    let (code, out) = run(&file, &["-TestKey", &tk, "-Root", root_s, "-Apply"]);
    assert_eq!(code, 0, "{out}");
    let now = env::read(&key.system(), "Path").unwrap().unwrap();
    assert_eq!(now.raw, r"C:\Windows;%SystemRoot%\system32");
    assert_eq!(now.kind, ValueKind::ExpandSz);
    let backup = fs::read_dir(root.join(r"data\backup"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with("-php-system"))
        .expect("backup folder")
        .path();
    assert!(backup.join("actions.json").is_file());
    assert!(backup.join("path-system.json").is_file());

    // Undo puts the old value back.
    let (code, out) = run(
        &file,
        &[
            "-TestKey",
            &tk,
            "-Root",
            root_s,
            "-Undo",
            backup.to_str().unwrap(),
            "-Apply",
        ],
    );
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        env::read(&key.system(), "Path").unwrap().unwrap().raw,
        before
    );
}

#[test]
fn the_php_script_never_touches_the_root_and_needs_a_php_of_workbench() {
    let t = TestDir::new("admin-php-refuse");
    let key = TestKey::new("admin-php-refuse");
    let root = t.path.join("wb");
    fs::create_dir_all(root.join("bin\\php")).unwrap();
    let file = t.path.join("s.ps1");
    fs::write(&file, script("system-path-php").unwrap().text).unwrap();
    env::write(
        &key.system(),
        "Path",
        &EnvValue {
            kind: ValueKind::Sz,
            raw: format!(r"{}\bin\php\current;C:\Windows", root.display()),
        },
    )
    .unwrap();
    let tk = key.system().subkey;
    let root_s = root.to_str().unwrap();
    // No PHP of Workbench installed: stops.
    let (code, out) = run(&file, &["-TestKey", &tk, "-Root", root_s]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("No PHP of Workbench"), "{out}");
    // An entry inside the root is never removed, nor is any other folder.
    fs::create_dir_all(root.join(r"bin\php\php-8.3.0-nts-Win32-vs16-x64")).unwrap();
    fs::write(
        root.join(r"bin\php\php-8.3.0-nts-Win32-vs16-x64\php.exe"),
        b"",
    )
    .unwrap();
    let before = env::read(&key.system(), "Path").unwrap().unwrap().raw;
    for other in [
        format!(r"{}\bin\wb", root.display()),
        r"C:\Windows".to_string(),
    ] {
        let (code, out) = run(
            &file,
            &["-TestKey", &tk, "-Root", root_s, "-Entry", &other, "-Apply"],
        );
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("never removed"), "{out}");
    }
    assert_eq!(
        env::read(&key.system(), "Path").unwrap().unwrap().raw,
        before
    );
}

#[test]
fn an_embedded_script_applies_and_undoes_through_the_wrapper() {
    let t = TestDir::new("admin-wrapper");
    let key = TestKey::new("admin-wrapper");
    let root = t.path.join("my wb");
    fs::create_dir_all(root.join(r"bin\php\php-8.3.0-nts-Win32-vs16-x64")).unwrap();
    fs::write(
        root.join(r"bin\php\php-8.3.0-nts-Win32-vs16-x64\php.exe"),
        b"",
    )
    .unwrap();
    let sys_php = t.path.join("sys php");
    fs::create_dir_all(&sys_php).unwrap();
    fs::write(sys_php.join("php.exe"), b"").unwrap();
    let before = format!(r"{};C:\Windows", sys_php.display());
    env::write(
        &key.system(),
        "Path",
        &EnvValue {
            kind: ValueKind::Sz,
            raw: before.clone(),
        },
    )
    .unwrap();
    let text = script("system-path-php").unwrap().text;
    let base = json!({ "TestKey": key.system().subkey, "Root": root, "Apply": true,
        "Entry": [sys_php] });
    let out = run_script(text, &base).unwrap();
    assert_eq!(out.code, 0, "{}", out.output);
    assert_eq!(
        env::read(&key.system(), "Path").unwrap().unwrap().raw,
        r"C:\Windows"
    );
    let backup = fs::read_dir(root.join(r"data\backup"))
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .path();
    let undo =
        json!({ "TestKey": key.system().subkey, "Root": root, "Apply": true, "Undo": backup });
    let out = run_script(text, &undo).unwrap();
    assert_eq!(out.code, 0, "{}", out.output);
    assert_eq!(
        env::read(&key.system(), "Path").unwrap().unwrap().raw,
        before
    );
}

#[test]
fn a_script_reads_the_user_path_of_the_plan() {
    let t = TestDir::new("admin-userenv");
    let l = a_root(&t);
    // A Yarn of Workbench, so the script gets to the user PATH check.
    fs::create_dir_all(l.root.join(r"bin\yarn\yarn-1.22.22\bin")).unwrap();
    fs::write(l.root.join(r"bin\yarn\yarn-1.22.22\bin\yarn.js"), b"").unwrap();
    fs::write(
        l.root.join(r"bin\yarn\yarn.cmd"),
        "rem Managed by Workbench\r\n",
    )
    .unwrap();
    let mut step = Step::new(Action::YarnSystem);
    step.options
        .user_env
        .insert("Path".into(), r"C:\nothing".into());
    let r = simulate(&l, &step).unwrap();
    assert!(
        r.output.contains("The user PATH does not have"),
        "{}",
        r.output
    );
    step.options.user_env.insert(
        "Path".into(),
        l.root.join(r"bin\yarn").display().to_string(),
    );
    let r = simulate(&l, &step).unwrap();
    // Past the check of the user PATH. What comes after reads the system
    // PATH of this machine, so its exit code is not asserted.
    assert!(r.output.contains("Yarn of Workbench:"), "{}", r.output);
}

/// The real chain of redirects and the real signer; downloads only.
/// `cargo test -p workbench-core real_vcredist -- --ignored`
#[test]
#[ignore = "downloads the VC++ installer of Microsoft"]
fn real_vcredist_download() {
    use crate::install::download::{FolderTrash, HttpFetcher, NoProgress, Tools};
    let t = TestDir::new("admin-vcredist");
    let l = a_root(&t);
    let fetcher = HttpFetcher::new().unwrap();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let tools = Tools {
        fetcher: &fetcher,
        trash: &trash,
        progress: &NoProgress,
    };
    let got = download_vcredist(&l, &tools).unwrap();
    assert!(got.path.is_file());
}

// ------------------------------------------------------- the elevated side

use std::cell::RefCell;

use serde_json::{Value, json};

use super::run::{Host, execute, result_path, run_script};
use crate::layout::Layout;

#[derive(Default)]
struct FakeHost {
    calls: RefCell<Vec<(String, Value)>>,
    fail: bool,
}

impl Host for FakeHost {
    fn script(&self, script: &str, params: &Value) -> crate::error::Result<Outcome> {
        self.calls
            .borrow_mut()
            .push((script.to_string(), params.clone()));
        Ok(Outcome {
            code: i32::from(self.fail),
            output: "ran".to_string(),
        })
    }

    fn vcredist(&self, _layout: &Layout) -> crate::error::Result<Outcome> {
        Ok(Outcome {
            code: 3010,
            output: "restart".to_string(),
        })
    }
}

fn a_root(t: &TestDir) -> Layout {
    let l = Layout::new(t.path.join("my wb"));
    fs::create_dir_all(l.root.join(r"etc\php")).unwrap();
    fs::write(l.profile_path(), "{}").unwrap();
    l
}

#[test]
fn the_parameters_reach_the_script_and_the_exit_code_comes_back() {
    let script = "param([switch]$Apply, [string]$Root, [string[]]$Entry, [string]$UserEnvJson)\r\n\
                  Write-Host \"apply=$Apply root=$Root n=$($Entry.Count) first=$($Entry[0])\"\r\n\
                  Write-Host ($UserEnvJson | ConvertFrom-Json).Path\r\n\
                  exit 2\r\n";
    let env = json!({ "Path": r"C:\Users\João\bin;%X%" }).to_string();
    let out = run_script(
        script,
        &json!({ "Apply": true, "Root": r"D:\my wb", "Entry": [r"C:\a b", r"C:\c"], "UserEnvJson": env }),
    )
    .unwrap();
    assert_eq!(out.code, 2, "{}", out.output);
    assert!(
        out.output
            .contains(r"apply=True root=D:\my wb n=2 first=C:\a b"),
        "{}",
        out.output
    );
    assert!(
        out.output.contains(r"C:\Users\João\bin;%X%"),
        "{}",
        out.output
    );
    // A script that just ends is 0; one that throws is 1.
    assert_eq!(run_script("param()", &json!({})).unwrap().code, 0);
    let bad = run_script("param()\r\nthrow 'boom'", &json!({})).unwrap();
    assert_eq!(bad.code, 1, "{}", bad.output);
    assert!(bad.output.contains("boom"), "{}", bad.output);
}

#[test]
fn a_simulation_of_an_embedded_script_runs_without_elevation() {
    let t = TestDir::new("admin-sim");
    let l = a_root(&t);
    // No PHP in the root: the script stops with its own message, code 2.
    let r = simulate(&l, &Step::new(Action::SystemPathPhp)).unwrap();
    assert_eq!(r.code, 2, "{}", r.output);
    assert!(r.output.contains("No PHP of Workbench"), "{}", r.output);
    assert!(!l.data_dir().join("backup").exists());
}

#[test]
fn the_values_that_do_not_fit_are_refused_before_the_script() {
    let t = TestDir::new("admin-values");
    let l = a_root(&t);
    let with = |action, f: &dyn Fn(&mut Step)| {
        let mut s = Step::new(action);
        f(&mut s);
        s.params(&l, true)
    };
    assert!(
        with(Action::DnsRule, &|s| s.options.address =
            Some("8.8.8.8".into()))
        .is_err()
    );
    assert!(
        with(Action::DnsRule, &|s| s.options.address =
            Some("127.0.0.53".into()))
        .is_ok()
    );
    assert!(
        with(Action::SshAgent, &|s| s.options.start_type =
            Some("Boot".into()))
        .is_err()
    );
    assert!(with(Action::WindowsService, &|_| {}).is_err());
    assert!(
        with(Action::WindowsService, &|s| s.options.service =
            Some("a b;c".into()))
        .is_err()
    );
    for undo in [r"..\x", "..", r"C:\Windows", "a/b", ""] {
        assert!(
            with(Action::Hosts, &|s| s.undo = Some(undo.into())).is_err(),
            "{undo}"
        );
    }
    let p = with(Action::Hosts, &|s| {
        s.undo = Some("20261212-010101-hosts".into())
    })
    .unwrap();
    assert!(
        p["Undo"]
            .as_str()
            .unwrap()
            .starts_with(p["Root"].as_str().unwrap())
    );
    assert!(
        with(Action::GitSystem, &|s| {
            s.options.user_env.insert("TEMP".into(), "x".into());
        })
        .is_err()
    );
    // The hosts file of a plan is never chosen by the plan.
    assert!(p.get("HostsPath").is_none() && p.get("TestKey").is_none());
}

#[test]
fn a_plan_changed_after_the_approval_runs_nothing() {
    let t = TestDir::new("admin-tamper");
    let l = a_root(&t);
    let (path, sha) = write_plan(&l, &Plan::new(&l, vec![Step::new(Action::Hosts)])).unwrap();
    let mut text = fs::read_to_string(&path).unwrap();
    text.push(' ');
    fs::write(&path, text).unwrap();
    let host = FakeHost::default();
    let e = execute(&host, &path, &sha, &l.root, |_| true).unwrap_err();
    assert!(e.to_string().contains("changed"), "{e}");
    assert!(host.calls.borrow().is_empty());
    // The plan is not in this root's tmp\admin: nothing written next to it
    // otherwise; here it is, so the reason is.
    let report: Report = serde_json::from_slice(&fs::read(result_path(&path)).unwrap()).unwrap();
    assert!(report.steps.is_empty());
    assert!(report.error.unwrap().contains("changed"));
}

#[test]
fn an_action_outside_the_list_is_refused() {
    let t = TestDir::new("admin-list");
    let l = a_root(&t);
    let path = t.path.join("plan.json");
    let body = json!({ "format": 1, "root": l.root, "steps": [{ "action": "format-disk" }] });
    let bytes = serde_json::to_vec(&body).unwrap();
    fs::write(&path, &bytes).unwrap();
    let host = FakeHost::default();
    assert!(execute(&host, &path, &plan_sha256(&bytes), &l.root, |_| true).is_err());
    assert!(host.calls.borrow().is_empty());
    assert!(Action::parse("format-disk").is_none());
    for a in Action::ALL {
        assert_eq!(Action::parse(a.id()), Some(*a));
        assert_eq!(a.script().is_none(), *a == Action::Vcredist, "{}", a.id());
    }
    assert_eq!(SCRIPTS.len(), Action::ALL.len() - 1);
}

#[test]
fn only_the_embedded_script_runs_and_only_for_its_own_real_root() {
    let t = TestDir::new("admin-own");
    let l = a_root(&t);
    // A script planted in the root is never read.
    fs::create_dir_all(l.root.join(r"scripts\phase9")).unwrap();
    fs::write(l.root.join(r"scripts\phase9\hosts-ADMIN.ps1"), "planted").unwrap();
    let steps = vec![Step::new(Action::Hosts), Step::new(Action::Vcredist)];
    let plan = Plan::new(&l, steps);
    let (path, sha) = write_plan(&l, &plan).unwrap();
    let host = FakeHost::default();
    // Another root, and a test root (the production check), are refused.
    assert!(execute(&host, &path, &sha, &t.path, |_| true).is_err());
    assert!(execute(&host, &path, &sha, &l.root, Layout::is_real).is_err());
    assert!(host.calls.borrow().is_empty());

    // Each plan runs once: a new one for the good run.
    let (path, sha) = write_plan(&l, &Plan::new(&l, plan.steps.clone())).unwrap();
    execute(&host, &path, &sha, &l.root, |_| true).unwrap();
    let calls = host.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, script("hosts").unwrap().text);
    assert_eq!(calls[0].1["Apply"], json!(true));
    let report: Report = serde_json::from_slice(&fs::read(result_path(&path)).unwrap()).unwrap();
    assert!(report.steps.iter().all(StepResult::ok), "{report:?}");
    drop(calls);
    // The result file is never written over.
    assert!(execute(&host, &path, &sha, &l.root, |_| true).is_err());
}

#[test]
fn the_first_failed_step_stops_the_plan() {
    let t = TestDir::new("admin-stop");
    let l = a_root(&t);
    let steps = vec![Step::new(Action::Hosts), Step::new(Action::NvmSystem)];
    let (path, sha) = write_plan(&l, &Plan::new(&l, steps)).unwrap();
    let host = FakeHost {
        fail: true,
        ..Default::default()
    };
    execute(&host, &path, &sha, &l.root, |_| true).unwrap();
    assert_eq!(host.calls.borrow().len(), 1);
}

#[test]
fn a_test_root_never_asks_for_administrator() {
    let t = TestDir::new("admin-ask");
    let l = a_root(&t);
    let e = request(
        &l,
        &l.root.join("Workbench.exe"),
        vec![Step::new(Action::Hosts)],
    )
    .unwrap_err();
    assert!(e.to_string().contains("test root"), "{e}");
}

#[test]
fn the_vc_runtime_comes_only_from_microsoft() {
    use crate::install::download::{Use, check_url, check_url_for};
    assert!(check_url(VC_REDIST_URL).is_ok());
    assert!(check_url("https://aka.ms/anything-else").is_err());
    let cdn = "https://download.visualstudio.microsoft.com/download/pr/x/VC_redist.x64.exe";
    assert!(check_url(cdn).is_err(), "redirect only");
    assert!(check_url_for(cdn, Use::Redirect).is_ok());
    assert!(
        check_url_for(
            "https://download.visualstudio.microsoft.com/other/x.exe",
            Use::Redirect
        )
        .is_err()
    );
    assert!(
        check_url_for(
            "https://aka.ms/vs/18/release/vc_redist.x64.exe",
            Use::Redirect
        )
        .is_ok()
    );
    assert!(check_url_for("https://aka.ms/elsewhere", Use::Redirect).is_err());
}

#[test]
fn a_pinned_executable_runs_and_cannot_be_swapped() {
    use super::pin::pin;
    use crate::platform::winapi;
    use std::time::Duration;
    let t = TestDir::new("admin-pin");
    let exe = t.path.join("Workbench.exe");
    let other = t.path.join("other.exe");
    let where_exe = winapi::system_directory().unwrap().join("where.exe");
    fs::copy(&where_exe, &exe).unwrap();
    fs::copy(&where_exe, &other).unwrap();
    let id = winapi::file_id(&exe).unwrap();

    let held = pin(&exe, Some(&id), Duration::ZERO).unwrap();
    // It still runs, and nothing takes its place.
    let ran = std::process::Command::new(&exe)
        .arg("cmd.exe")
        .output()
        .unwrap();
    assert!(ran.status.success());
    assert!(fs::write(&exe, b"x").is_err());
    assert!(fs::rename(&exe, t.path.join("old.exe")).is_err());
    assert!(fs::rename(&other, &exe).is_err());
    assert!(fs::remove_file(&exe).is_err());
    drop(held);

    // Swapped between the start of Workbench and the request: refused.
    fs::rename(&exe, t.path.join("old.exe")).unwrap();
    fs::rename(&other, &exe).unwrap();
    let e = pin(&exe, Some(&id), Duration::ZERO).unwrap_err();
    assert!(e.to_string().contains("was replaced"), "{e}");
    // A file someone is writing is not pinned.
    let busy = fs::OpenOptions::new().write(true).open(&exe).unwrap();
    assert!(pin(&exe, None, Duration::ZERO).is_err());
    drop(busy);
    assert!(pin(&exe, None, Duration::ZERO).is_ok());
}

#[test]
fn a_signed_build_asks_only_with_its_own_publisher() {
    use super::pin::check_publisher;
    let exe = Path::new("Workbench.exe");
    let ours = crate::selfupdate::PUBLISHER;
    assert!(check_publisher(true, Some(ours), exe).is_ok());
    assert!(check_publisher(true, None, exe).is_err());
    assert!(check_publisher(true, Some("Somebody Else"), exe).is_err());
    // An unsigned build has no publisher to ask for.
    assert!(check_publisher(false, None, exe).is_ok());
}

/// `cli-system` (phase 25): only the entries given, each one a folder with a
/// program of that CLI and nothing else, with the CLI of Workbench installed
/// and in the user PATH; the backup and the undo.
#[test]
fn cli_system_takes_out_only_a_folder_of_that_cli() {
    let t = TestDir::new("admin-cli-system");
    let l = a_root(&t);
    let k = TestKey::new("admin-cli-system");
    let msi = t.path.join("GitHub CLI");
    let docker = t.path.join("Docker");
    for (d, names) in [
        (&msi, &["gh.exe"][..]),
        (&docker, &["gh.exe", "docker.exe"][..]),
    ] {
        fs::create_dir_all(d).unwrap();
        for n in names {
            fs::write(d.join(n), "a program").unwrap();
        }
    }
    let before = format!(
        r"C:\Windows\System32;{}\;{}",
        msi.display(),
        docker.display()
    );
    k.set_system_path(&before, ValueKind::ExpandSz);
    let script = script("cli-system").unwrap().text;
    let ours = l.root.join(r"bin\gh\current\bin").display().to_string();
    let run_with = |entry: &str, user_path: &str, apply: bool| {
        let mut p = json!({
            "Root": l.root.display().to_string(),
            "TestKey": format!(r"{}\SystemEnvironment", k.base),
            "Cli": "gh",
            "Entry": [entry],
            "UserEnvJson": json!({ "Path": user_path }).to_string(),
        });
        if apply {
            p["Apply"] = json!(true);
        }
        run_script(script, &p).unwrap()
    };
    let msi_entry = format!(r"{}\", msi.display());
    let system = || env::read_path(&k.system()).unwrap();

    // The values are checked before the script: a CLI only detected, none,
    // and no entry.
    let step = |cli: Option<&str>, entries: &[&str]| {
        let mut s = Step::new(Action::CliSystem);
        s.options.cli = cli.map(str::to_string);
        s.options.entries = entries.iter().map(|e| e.to_string()).collect();
        s.params(&l, true)
    };
    assert!(step(Some("aws"), &[&msi_entry]).is_err());
    assert!(step(None, &[&msi_entry]).is_err());
    assert!(step(Some("gh"), &[]).is_err());
    assert!(step(Some("gh"), &["a;b"]).is_err());
    assert_eq!(step(Some("gh"), &[&msi_entry]).unwrap()["Cli"], "gh");

    // Without the gh of Workbench.
    let r = run_with(&msi_entry, &ours, true);
    assert_eq!(r.code, 2, "{}", r.output);
    crate::testing::fake_cli_install(&l, "gh", "2.80.1");
    // Not in the user PATH, a folder with another program, one not in the
    // system PATH: nothing changes.
    for (entry, user) in [
        (msi_entry.as_str(), r"C:\elsewhere"),
        (&docker.display().to_string(), ours.as_str()),
        (r"C:\not-there", ours.as_str()),
    ] {
        let r = run_with(entry, user, true);
        assert_eq!(r.code, 2, "{entry}: {}", r.output);
    }
    assert_eq!(system().raw, before);
    // The simulation writes nothing.
    let r = run_with(&msi_entry, &ours, false);
    assert_eq!(r.code, 0, "{}", r.output);
    assert_eq!(system().raw, before);
    assert!(!l.data_dir().join("backup").exists());

    let r = run_with(&msi_entry, &ours, true);
    assert_eq!(r.code, 0, "{}", r.output);
    let after = system();
    assert_eq!(
        after.raw,
        format!(r"C:\Windows\System32;{}", docker.display())
    );
    assert_eq!(after.kind, ValueKind::ExpandSz);
    assert!(msi.join("gh.exe").is_file(), "the program stays");
    let backup = fs::read_dir(l.data_dir().join("backup"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with("-cli-system"))
        .expect("the backup")
        .path();
    let undo = json!({
        "Root": l.root.display().to_string(),
        "TestKey": format!(r"{}\SystemEnvironment", k.base),
        "Undo": backup.display().to_string(),
        "Apply": true,
    });
    let r = run_script(script, &undo).unwrap();
    assert_eq!(r.code, 0, "{}", r.output);
    assert_eq!(system().raw, before);
}
