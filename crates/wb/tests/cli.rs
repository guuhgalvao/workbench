//! Runs the `wb` binary against a fake root and fake registry keys.

use std::path::Path;
use std::process::{Command, Output};

use workbench_core::Layout;
use workbench_core::platform::env::{self, ValueKind};
use workbench_core::testing::{FAKE_INI, TestDir, TestKey, fake_build, install_profile};

struct World {
    t: TestDir,
    l: Layout,
    k: TestKey,
}

fn ini_for(l: &Layout, dir: &Path) -> String {
    FAKE_INI
        .replace("\r\n", "\n")
        .replace("{root}", &l.root.to_string_lossy().replace('\\', "/"))
        .replace("{versionDir}", &dir.to_string_lossy().replace('\\', "/"))
}

fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = t.layout();
    let k = TestKey::new(tag);
    for name in [
        "php-8.3.36-1-nts-Win32-vs16-x64",
        "php-8.4.27-1-nts-Win32-vs17-x64",
    ] {
        let dir = l.php_dir().join(name);
        fake_build(&l, name, Some(&ini_for(&l, &dir)));
    }
    install_profile(&l);
    k.set_user_path(
        &format!(r"{};C:\Users\x\bin", l.current_link().display()),
        ValueKind::Sz,
    );
    k.set_system_path(r"C:\Windows\System32;C:\Windows", ValueKind::ExpandSz);
    World { t, l, k }
}

impl World {
    /// A Composer of the Workbench, active: only then is `COMPOSER_HOME` set.
    fn with_composer(&self) {
        let dir = self.l.composer_dir().join("composer-2.11.0");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("composer.phar"), "composer 2.11.0 (fake)").unwrap();
        let o = self.wb(&["composer", "use", "2.11.0"]);
        assert!(o.status.success(), "{}", stderr(&o));
    }

    fn wb(&self, args: &[&str]) -> Output {
        let root = self.l.root.to_string_lossy().into_owned();
        let user = self.k.user_arg();
        let system = self.k.system_arg();
        Command::new(env!("CARGO_BIN_EXE_wb"))
            .args([
                "--root",
                &root,
                "--user-env-key",
                &user,
                "--system-env-key",
                &system,
            ])
            .args(args)
            .output()
            .expect("run wb")
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn php_use_list_and_current() {
    let w = world("cli-php");
    let o = w.wb(&["php", "current"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("does not exist"), "{}", stderr(&o));

    let o = w.wb(&["php", "use", "8.4"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("junction created"), "{}", stdout(&o));

    let o = w.wb(&["php", "use", "8.3"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("PHP 8.3.36-1 is now active"), "{out}");
    assert!(out.contains("was php-8.4.27-1-nts-Win32-vs17-x64"), "{out}");
    assert!(out.contains("Open terminals see the change"), "{out}");

    let o = w.wb(&["php", "current"]);
    assert!(o.status.success());
    assert!(stdout(&o).starts_with("8.3.36-1 ("), "{}", stdout(&o));

    let o = w.wb(&["php", "list"]);
    let out = stdout(&o);
    assert!(out.contains("* 8.3.36-1"), "{out}");
    assert!(out.contains("  8.4.27-1"), "{out}");

    let o = w.wb(&["php", "list", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["active"], "php-8.3.36-1-nts-Win32-vs16-x64");
    assert_eq!(v["builds"].as_array().unwrap().len(), 2);

    let o = w.wb(&["php", "use", "7.4"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("no PHP build matches '7.4'"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn php_use_warns_when_the_user_path_misses_current() {
    let w = world("cli-nopath");
    w.k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    let o = w.wb(&["php", "use", "8.4"]);
    assert!(o.status.success());
    assert!(
        stdout(&o).contains("warning: the user PATH does not have"),
        "{}",
        stdout(&o)
    );
    assert!(stdout(&o).contains("run: wb path ensure --apply"));
    // The switch does not write the registry.
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, r"C:\Users\x\bin");
}

#[test]
fn doctor_points_out_a_simulated_system_path_conflict() {
    let w = world("cli-doctor");
    assert!(w.wb(&["php", "use", "8.3"]).status.success());

    let o = w.wb(&["doctor"]);
    let out = stdout(&o);
    assert!(!out.contains("system-path-php"), "{out}");
    assert!(o.status.success(), "{out}");

    let build = w.l.php_dir().join("php-8.3.36-1-nts-Win32-vs16-x64");
    w.k.set_system_path(
        &format!(r"C:\Windows\System32;{};C:\Windows", build.display()),
        ValueKind::ExpandSz,
    );
    let o = w.wb(&["doctor"]);
    let out = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("x error   system-path-php"), "{out}");
    assert!(out.contains(&build.display().to_string()), "{out}");

    let o = w.wb(&["doctor", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(
        v.as_array()
            .unwrap()
            .iter()
            .any(|f| f["code"] == "system-path-php")
    );
}

#[test]
fn path_backup_and_restore() {
    let w = world("cli-path");
    let original = env::read_path(&w.k.user()).unwrap();

    let o = w.wb(&["path", "backup"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        stdout(&o).contains("Backed up the user PATH (REG_SZ, 2 entries)"),
        "{}",
        stdout(&o)
    );

    let o = w.wb(&["path", "restore", "--latest"]);
    assert!(o.status.success());
    assert!(stdout(&o).contains("No changes"), "{}", stdout(&o));

    w.k.set_user_path(r"C:\changed", ValueKind::ExpandSz);
    let o = w.wb(&["path", "restore", "--latest"]);
    let out = stdout(&o);
    assert!(o.status.success());
    assert!(out.contains("Simulation: nothing was written"), "{out}");
    assert!(out.contains(r"  - C:\changed"), "{out}");
    assert!(out.contains("REG_EXPAND_SZ -> REG_SZ"), "{out}");
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, r"C:\changed");

    let o = w.wb(&["path", "restore", "--latest", "--apply"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{out}{}", stderr(&o));
    assert!(out.contains("Restored the user PATH"), "{out}");
    assert!(out.contains("no WM_SETTINGCHANGE broadcast"), "{out}");
    assert_eq!(env::read_path(&w.k.user()).unwrap(), original);
    // Two backups: the first one and the value before the restore.
    let backups: Vec<_> = std::fs::read_dir(w.l.backup_dir()).unwrap().collect();
    assert_eq!(backups.len(), 2);
    let _ = &w.t;
}

#[test]
fn system_path_is_never_written() {
    let w = world("cli-system");
    assert!(
        w.wb(&["path", "backup", "--scope", "system"])
            .status
            .success()
    );
    w.k.set_system_path(r"C:\changed", ValueKind::Sz);
    let o = w.wb(&[
        "path", "restore", "--latest", "--scope", "system", "--apply",
    ]);
    assert!(!o.status.success());
    assert!(stdout(&o).contains("never written by wb"), "{}", stdout(&o));
    assert_eq!(env::read_path(&w.k.system()).unwrap().raw, r"C:\changed");
}

#[test]
fn key_overrides_outside_workbench_test_are_refused() {
    let o = Command::new(env!("CARGO_BIN_EXE_wb"))
        .args(["--user-env-key", r"HKCU\Environment", "path", "backup"])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains(r"must be under HKCU\Software\WorkbenchTest"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn integrate_and_disconnect() {
    let w = world("cli-integrate");
    w.with_composer();
    let rest = r"%USERPROFILE%\bin;C:\Users\x\bin";
    w.k.set_user_path(rest, ValueKind::ExpandSz);

    let o = w.wb(&["integrate"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{out}{}", stderr(&o));
    for e in w.l.integration_entries() {
        assert!(
            out.contains(&format!("  + {}  (at the start)", e.display())),
            "{out}"
        );
    }
    assert!(out.contains("COMPOSER_HOME: set to"), "{out}");
    assert!(
        out.contains("is missing; created for php-8.4.27-1-nts-Win32-vs17-x64"),
        "{out}"
    );
    assert!(out.contains("Simulation: nothing was written"), "{out}");
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, rest);

    let o = w.wb(&["integrate", "--apply", "--version", "8.3"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{out}{}", stderr(&o));
    assert!(
        out.contains("Integrated. The previous values were saved to:"),
        "{out}"
    );
    assert!(out.contains("php-8.3.36-1-nts-Win32-vs16-x64"), "{out}");
    assert!(out.contains("no WM_SETTINGCHANGE broadcast"), "{out}");
    let v = env::read_path(&w.k.user()).unwrap();
    assert_eq!(v.kind, ValueKind::ExpandSz);
    assert!(v.raw.ends_with(rest), "{}", v.raw);

    let o = w.wb(&["integrate"]);
    assert!(
        stdout(&o).contains("Nothing to do: this PC is already integrated."),
        "{}",
        stdout(&o)
    );
    let o = w.wb(&["doctor", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(
        !v.as_array()
            .unwrap()
            .iter()
            .any(|f| f["fixes"].as_array().is_some_and(|x| !x.is_empty())),
        "{v}"
    );

    let o = w.wb(&["disconnect"]);
    let out = stdout(&o);
    assert!(out.contains("COMPOSER_HOME: removed"), "{out}");
    assert!(out.contains("Simulation: nothing was written"), "{out}");
    let o = w.wb(&["disconnect", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(env::read_path(&w.k.user()).unwrap().raw, rest);
    assert_eq!(env::read(&w.k.user(), "COMPOSER_HOME").unwrap(), None);
    assert!(w.l.current_link().exists());
    let o = w.wb(&["disconnect"]);
    assert!(stdout(&o).contains("Nothing to do: this PC is not integrated."));
    assert_eq!(std::fs::read_dir(w.l.backup_dir()).unwrap().count(), 2);
}

#[test]
fn integrate_keeps_another_composer_home_unless_asked() {
    let w = world("cli-home");
    for e in w.l.integration_entries() {
        let mut p = env::read_path(&w.k.user()).unwrap().raw;
        p = format!("{};{p}", e.display());
        w.k.set_user_path(&p, ValueKind::Sz);
    }
    assert!(w.wb(&["php", "use", "8.4"]).status.success());
    w.with_composer();
    w.k.set_user_value("COMPOSER_HOME", r"C:\other", ValueKind::Sz);

    let o = w.wb(&["integrate", "--apply"]);
    let out = stdout(&o);
    assert!(out.contains(r"COMPOSER_HOME: is C:\other (kept"), "{out}");
    assert!(out.contains("Nothing was written."), "{out}");
    assert_eq!(
        env::read(&w.k.user(), "COMPOSER_HOME")
            .unwrap()
            .unwrap()
            .raw,
        r"C:\other"
    );

    let o = w.wb(&["integrate", "--apply", "--replace-composer-home"]);
    assert!(
        stdout(&o).contains(r"replaced: C:\other ->"),
        "{}",
        stdout(&o)
    );
    assert_eq!(
        env::read(&w.k.user(), "COMPOSER_HOME")
            .unwrap()
            .unwrap()
            .raw,
        w.l.composer_home().display().to_string()
    );
}

#[test]
fn path_ensure_adds_current_only_with_apply() {
    let w = world("cli-ensure");
    w.k.set_user_path(r"%USERPROFILE%\bin;C:\Users\x\bin", ValueKind::ExpandSz);
    let current = w.l.current_link().display().to_string();

    let o = w.wb(&["doctor", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let f = v
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["code"] == "user-path-missing-current")
        .expect("finding");
    assert_eq!(f["fixes"][0], "add-current-to-user-path");
    assert_eq!(f["fixes"][1], "integrate");

    let o = w.wb(&["path", "ensure"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{out}");
    assert!(
        out.contains(&format!("  + {current}  (at the start)")),
        "{out}"
    );
    assert!(out.contains("Simulation: nothing was written"), "{out}");
    assert_eq!(
        env::read_path(&w.k.user()).unwrap().raw,
        r"%USERPROFILE%\bin;C:\Users\x\bin"
    );

    let o = w.wb(&["path", "ensure", "--apply"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{out}{}", stderr(&o));
    assert!(out.contains("Updated the user PATH"), "{out}");
    assert!(out.contains("no WM_SETTINGCHANGE broadcast"), "{out}");
    let v = env::read_path(&w.k.user()).unwrap();
    assert_eq!(v.kind, ValueKind::ExpandSz);
    assert_eq!(
        v.raw,
        format!(r"{current};%USERPROFILE%\bin;C:\Users\x\bin")
    );
    assert_eq!(std::fs::read_dir(w.l.backup_dir()).unwrap().count(), 1);

    let o = w.wb(&["path", "ensure", "--apply"]);
    assert!(stdout(&o).contains("No changes"), "{}", stdout(&o));
    assert_eq!(std::fs::read_dir(w.l.backup_dir()).unwrap().count(), 1);

    let o = w.wb(&["doctor", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(
        !v.as_array()
            .unwrap()
            .iter()
            .any(|f| f["code"] == "user-path-missing-current")
    );
}

#[test]
fn autostart_on_and_off_only_with_apply() {
    let w = world("cli-autostart");
    let run = w.k.user_arg();
    let path_before = env::read(&w.k.user(), "Path").unwrap();
    let ab = |args: &[&str]| {
        let mut a = vec!["--run-key", run.as_str(), "autostart"];
        a.extend_from_slice(args);
        w.wb(&a)
    };

    let o = ab(&[]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("off (no value)"), "{}", stdout(&o));

    let o = ab(&["on"]);
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
    assert!(env::read(&w.k.user(), "Workbench").unwrap().is_none());

    let o = ab(&["on", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let v = env::read(&w.k.user(), "Workbench").unwrap().unwrap();
    let exe = w.l.workbench_exe();
    assert_eq!(v.raw, format!("\"{}\" --tray", exe.display()));
    assert!(stdout(&ab(&["on", "--apply"])).contains("Nothing to do"));

    let o = ab(&["off", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(env::read(&w.k.user(), "Workbench").unwrap().is_none());
    assert_eq!(env::read(&w.k.user(), "Path").unwrap(), path_before);

    // Another path: refused without --replace.
    w.k.set_user_value("Workbench", r"D:\old\Workbench.exe", ValueKind::Sz);
    let o = ab(&["on", "--apply"]);
    assert!(!o.status.success());
    assert!(stdout(&o).contains("another path"), "{}", stdout(&o));
    assert_eq!(
        env::read(&w.k.user(), "Workbench").unwrap().unwrap().raw,
        r"D:\old\Workbench.exe"
    );
    assert!(ab(&["on", "--apply", "--replace"]).status.success());
    assert_eq!(
        env::read(&w.k.user(), "Workbench").unwrap().unwrap().raw,
        format!("\"{}\" --tray", exe.display())
    );
}

#[test]
fn autostart_refuses_a_real_run_key_override() {
    let w = world("cli-autostart-key");
    let o = w.wb(&[
        "--run-key",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        "autostart",
        "on",
        "--apply",
    ]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("WorkbenchTest"), "{}", stderr(&o));
}

impl World {
    /// `wb` with a fake download server and a fake Recycle Bin.
    fn wb_offline(&self, args: &[&str]) -> Output {
        let server = self.t.path.join("server");
        let trash = self.t.path.join("trash");
        let mut all = vec![
            "--catalog-dir",
            server.to_str().unwrap(),
            "--trash-dir",
            trash.to_str().unwrap(),
        ];
        all.extend_from_slice(args);
        self.wb(&all)
    }

    fn server(&self) {
        workbench_core::testing::fake_catalog(
            &self.t.path.join("server"),
            &[
                "php-8.3.36-1-nts-Win32-vs16-x64",
                "php-8.5.12-1-nts-Win32-vs17-x64",
            ],
            &["php-8.3.35-nts-Win32-vs16-x64"],
            &["8.3"],
        );
    }

    fn php_dir(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.l.php_dir())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
}

#[test]
fn php_available_lists_states() {
    let w = world("cli-avail");
    w.server();
    let o = w.wb_offline(&["php", "available", "--json"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let state = |name: &str| {
        v["builds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["name"] == name)
            .unwrap()["state"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(state("php-8.3.36-1-nts-Win32-vs16-x64"), "installed");
    assert_eq!(state("php-8.3.35-nts-Win32-vs16-x64"), "available");
    let o = w.wb_offline(&["php", "available"]);
    let out = stdout(&o);
    assert!(
        out.contains("PHP 8.5\n  + 8.5.12-1   vs17  available"),
        "{out}"
    );
    assert!(
        out.contains("= 8.3.36-1   vs16  installed  latest"),
        "{out}"
    );
}

#[test]
fn php_install_simulates_and_a_failed_install_leaves_bin_php_untouched() {
    let w = world("cli-install");
    w.server();
    let before = w.php_dir();
    let o = w.wb_offline(&["php", "install", "8.3.35"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("SHA-256 from the SPDX file"), "{out}");
    assert!(out.contains("Simulation: nothing was changed"), "{out}");
    assert!(
        !w.l.downloads_dir().join("php").exists(),
        "nothing downloaded"
    );

    // The fake php.exe of the zip cannot run: the install stops in staging.
    let o = w.wb_offline(&["php", "install", "8.3.35", "--apply"]);
    assert!(!o.status.success());
    assert_eq!(w.php_dir(), before);
    assert!(
        w.t.path
            .join(r"trash\php-8.3.35-nts-Win32-vs16-x64")
            .is_dir(),
        "staging went to the trash"
    );
    // The verified zip stays for the next try.
    assert!(
        w.l.downloads_dir()
            .join(r"php\php-8.3.35-nts-Win32-vs16-x64.zip")
            .is_file()
    );

    let o = w.wb_offline(&["php", "install", "8.3"]);
    assert!(stderr(&o).contains("already installed"), "{}", stderr(&o));
}

#[test]
fn php_remove_refuses_the_active_build_and_uses_the_trash() {
    let w = world("cli-remove");
    assert!(w.wb(&["php", "use", "8.4"]).status.success());
    let o = w.wb_offline(&["php", "remove", "8.4"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("active version"), "{}", stderr(&o));

    let o = w.wb_offline(&["php", "remove", "8.3"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
    assert!(
        w.l.php_dir()
            .join("php-8.3.36-1-nts-Win32-vs16-x64")
            .is_dir()
    );

    let o = w.wb_offline(&["php", "remove", "8.3", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        !w.l.php_dir()
            .join("php-8.3.36-1-nts-Win32-vs16-x64")
            .exists()
    );
    assert!(
        w.t.path
            .join(r"trash\php-8.3.36-1-nts-Win32-vs16-x64")
            .is_dir()
    );
}

#[test]
fn test_folders_need_a_fake_root() {
    let o = Command::new(env!("CARGO_BIN_EXE_wb"))
        .args(["--catalog-dir", r"C:\x", "php", "available"])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(stderr(&o).contains("--root"), "{}", stderr(&o));
}

#[test]
fn php_profile_show_set_and_validation() {
    let w = world("cli-profile");
    let o = w.wb(&["php", "profile", "show", "--json"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["draft"]["extensions"].as_array().unwrap().len(), 18);
    assert!(
        v["known"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["key"] == "memory_limit")
    );

    let before = std::fs::read_to_string(w.l.profile_path()).unwrap();
    let o = w.wb(&["php", "profile", "set", "memory_limit", "1024M"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("+    \"memory_limit\": \"1024M\","), "{out}");
    assert!(out.contains("Simulation"), "{out}");
    assert_eq!(std::fs::read_to_string(w.l.profile_path()).unwrap(), before);

    let o = w.wb(&["php", "profile", "set", "memory_limit", "1024M", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let after = std::fs::read_to_string(w.l.profile_path()).unwrap();
    assert_eq!(
        after,
        before.replace("\"2048M\"", "\"1024M\""),
        "only that line changes"
    );
    let backups: Vec<_> = std::fs::read_dir(w.l.backup_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with("-profile"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        std::fs::read_to_string(backups[0].path().join("profile.json")).unwrap(),
        before
    );

    // Invalid value: refused, nothing written.
    let o = w.wb(&["php", "profile", "set", "memory_limit", "lots", "--apply"]);
    assert!(!o.status.success());
    assert!(
        stdout(&o).contains("! error: memory_limit = lots"),
        "{}",
        stdout(&o)
    );
    assert_eq!(std::fs::read_to_string(w.l.profile_path()).unwrap(), after);

    // Extensions: add one, list the available ones.
    let o = w.wb(&["php", "profile", "ext", "add", "sockets", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        std::fs::read_to_string(w.l.profile_path())
            .unwrap()
            .contains("\"zip\",\n    \"sockets\"\n")
    );
    let o = w.wb(&["php", "profile", "ext", "available"]);
    assert!(stdout(&o).contains("* sockets"), "{}", stdout(&o));

    let o = w.wb(&["php", "override", "show", "8.3"]);
    assert!(stdout(&o).contains("has no override"), "{}", stdout(&o));
}

#[test]
fn node_available_use_remove_and_which() {
    let w = world("cli-node");
    let server = w.t.path.join("server");
    workbench_core::testing::fake_node_dist(
        &server,
        &[("26.13.1", "Lithium"), ("24.22.3", "Krypton")],
    );
    let server_s = server.to_string_lossy().into_owned();
    let trash = w.t.path.join("trash").to_string_lossy().into_owned();
    let wbx = |args: &[&str]| {
        let mut a = vec![
            "--catalog-dir",
            server_s.as_str(),
            "--trash-dir",
            trash.as_str(),
        ];
        a.extend_from_slice(args);
        w.wb(&a)
    };
    let o = wbx(&["node", "available"]);
    let out = stdout(&o);
    assert!(out.contains("Node 26 (LTS Lithium)"), "{out}");
    assert!(out.contains("+ 24.22.3"), "{out}");

    let o = wbx(&["node", "install", "lts"]);
    let out = stdout(&o);
    assert!(out.contains("Install Node 26.13.1"), "{out}");
    assert!(out.contains("SHA-256 from SHASUMS256.txt"), "{out}");
    assert!(out.contains("Simulation: nothing was changed"), "{out}");

    workbench_core::testing::fake_node_install(&w.l, "26.13.1", &[]);
    workbench_core::testing::fake_node_install(&w.l, "24.22.3", &[]);
    let o = w.wb(&["node", "use", "24"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("Node 24.22.3 is now active (junction created)"));
    let o = w.wb(&["node", "list"]);
    assert!(stdout(&o).contains("* 24.22.3"), "{}", stdout(&o));
    let o = wbx(&["node", "remove", "24", "--apply"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("is the active Node version"),
        "{}",
        stderr(&o)
    );
    let o = wbx(&["node", "remove", "26", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(!w.l.node_dir().join("node-v26.13.1-win-x64").exists());

    let proj = w.t.path.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(proj.join(".nvmrc"), "24\n").unwrap();
    let o = wbx(&["node", "which", &proj.to_string_lossy()]);
    assert!(stdout(&o).contains("uses Node 24.22.3"), "{}", stdout(&o));

    // Without the elevated script, migrate-nvm refuses.
    std::fs::create_dir_all(w.l.nvm_dir()).unwrap();
    w.k.set_system_path(&w.l.nvm_dir().to_string_lossy(), ValueKind::Sz);
    let o = w.wb(&["node", "migrate-nvm", "--apply"]);
    assert!(!o.status.success());
    assert!(
        stdout(&o).contains("wb admin run nvm-system"),
        "{}",
        stdout(&o)
    );
    assert!(w.l.nvm_dir().is_dir());
}

#[test]
fn python_available_use_which_venv_fix_and_remove() {
    let w = world("cli-python");
    let server = w.t.path.join("server");
    workbench_core::testing::fake_python_releases(
        &server,
        &["20261201"],
        "20261201",
        &["3.13.18", "3.12.16"],
    );
    workbench_core::testing::fake_uv_releases(&server, &["0.13.12"]);
    let server_s = server.to_string_lossy().into_owned();
    let trash = w.t.path.join("trash").to_string_lossy().into_owned();
    let wbx = |args: &[&str]| {
        let mut a = vec![
            "--catalog-dir",
            server_s.as_str(),
            "--trash-dir",
            trash.as_str(),
        ];
        a.extend_from_slice(args);
        w.wb(&a)
    };
    let o = wbx(&["python", "available"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out.contains("Python 3.13"), "{out}");
    assert!(out.contains("+ 3.12.16"), "{out}");
    let o = wbx(&["python", "install", "3.13"]);
    let out = stdout(&o);
    assert!(out.contains("Install Python 3.13.18"), "{out}");
    assert!(out.contains("SHA256SUMS"), "{out}");
    assert!(out.contains("Simulation: nothing was changed"), "{out}");
    let o = wbx(&["uv", "install", "latest"]);
    let out = stdout(&o);
    assert!(out.contains("Install uv 0.13.12"), "{out}");

    workbench_core::testing::fake_python_install(&w.l, "3.13.18");
    let old = workbench_core::testing::fake_python_install(&w.l, "3.12.16");
    let o = w.wb(&["python", "use", "3.13"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("Python 3.13.18 is now active"));
    assert!(w.l.python_dir().join("3.12").is_dir(), "line junctions");

    // A project on 3.12 with a venv on the version folder.
    let proj = w.l.apps_dir().join("py");
    std::fs::create_dir_all(proj.join(".venv")).unwrap();
    std::fs::write(proj.join(".python-version"), "3.12\n").unwrap();
    std::fs::write(
        proj.join(r".venv\pyvenv.cfg"),
        format!(
            "home = {}\r\ninclude-system-site-packages = false\r\nversion_info = 3.12.16\r\n",
            old.display()
        ),
    )
    .unwrap();
    let o = wbx(&["python", "which", &proj.to_string_lossy()]);
    let out = stdout(&o);
    assert!(out.contains("uses Python 3.12.16"), "{out}");
    assert!(out.contains("on the version folder"), "{out}");

    let o = wbx(&["python", "remove", "3.12"]);
    assert!(stdout(&o).contains("uses it"), "{}", stdout(&o));

    let venv = proj.join(".venv").to_string_lossy().into_owned();
    let o = w.wb(&["python", "venv", "fix", &venv]);
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
    let o = w.wb(&["python", "venv", "fix", &venv, "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let cfg = std::fs::read_to_string(proj.join(r".venv\pyvenv.cfg")).unwrap();
    assert!(
        cfg.contains(&format!(
            "home = {}",
            w.l.python_dir().join("3.12").display()
        )),
        "{cfg}"
    );
}

#[test]
fn mysql_and_mailpit_versions_services_and_the_copy() {
    let w = world("cli-services");
    let server = w.t.path.join("server");
    workbench_core::testing::fake_mysql_server(&server, &["8.4.13.1", "8.4.3"]);
    workbench_core::testing::fake_mailpit_releases(&server, &["1.34.0"]);
    let server_s = server.to_string_lossy().into_owned();
    let trash = w.t.path.join("trash").to_string_lossy().into_owned();
    let wbx = |args: &[&str]| {
        let mut a = vec![
            "--catalog-dir",
            server_s.as_str(),
            "--trash-dir",
            trash.as_str(),
        ];
        a.extend_from_slice(args);
        w.wb(&a)
    };
    let o = wbx(&["mysql", "available"]);
    let out = stdout(&o);
    assert!(out.contains("MySQL 8.4 (LTS)"), "{out}");
    assert!(out.contains("+ 8.4.13.1"), "{out}");
    let o = wbx(&["mysql", "install", "8.4"]);
    let out = stdout(&o);
    assert!(out.contains("Install MySQL 8.4.13.1"), "{out}");
    assert!(out.contains("the .md5 of cdn.mysql.com"), "{out}");
    assert!(out.contains("Simulation: nothing was changed"), "{out}");
    let o = wbx(&["mailpit", "available"]);
    assert!(stdout(&o).contains("+ 1.34.0"), "{}", stdout(&o));

    // Services without the tray: listed as stopped.
    let dir = workbench_core::testing::fake_mysql_install(&w.l, "8.4.13.1");
    workbench_core::testing::fake_mysql_install(&w.l, "8.4.3");
    let o = w.wb(&["mysql", "use", "8.4.13.1"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let o = w.wb(&["service", "list"]);
    let out = stdout(&o);
    assert!(out.contains("mysql"), "{out}");
    assert!(out.contains("The Workbench tray is not running"), "{out}");
    let o = w.wb(&["service", "logs", "mysql"]);
    assert!(stdout(&o).contains("No log yet"), "{}", stdout(&o));

    // "Start with Workbench" only with --apply.
    let o = w.wb(&["service", "autostart", "mysql", "on"]);
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
    assert!(!w.l.settings_path().exists());
    let o = w.wb(&["service", "autostart", "mysql", "on", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        std::fs::read_to_string(w.l.settings_path())
            .unwrap()
            .contains("\"autostart\": true")
    );

    // my.ini: created with a diff, on a high port.
    let o = w.wb(&["mysql", "config", "--port", "47306", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        std::fs::read_to_string(w.l.mysql_ini())
            .unwrap()
            .contains("port=47306")
    );

    // The copy of a fake data folder of Laragon.
    let src = w.t.path.join(r"laragon\data\mysql-8.4");
    std::fs::create_dir_all(src.join("app")).unwrap();
    std::fs::write(src.join("mysql.ibd"), vec![1u8; 2000]).unwrap();
    std::fs::write(src.join(r"app\t.ibd"), vec![2u8; 1000]).unwrap();
    std::fs::write(
        src.join("mysql_upgrade_history"),
        r#"{"upgrade_history":[{"version":"8.4.3"}]}"#,
    )
    .unwrap();
    std::fs::write(
        src.join("mysqld.log"),
        "ready for connections\nShutdown complete\n",
    )
    .unwrap();
    let from = src.to_string_lossy().into_owned();
    let o = wbx(&["mysql", "migrate-laragon", "--from", &from]);
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
    assert!(!w.l.mysql_data_dir("8.4").exists());
    let o = wbx(&["mysql", "migrate-laragon", "--from", &from, "--apply"]);
    assert!(o.status.success(), "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("Copied 4 files"), "{}", stdout(&o));
    assert!(w.l.mysql_data_dir("8.4").join(r"app\t.ibd").is_file());
    assert!(src.join("mysql.ibd").is_file(), "the source stays");

    // An older version than the data is refused.
    std::fs::write(
        w.l.mysql_data_dir("8.4").join("mysql_upgrade_history"),
        r#"{"upgrade_history":[{"version":"8.4.13.1"}]}"#,
    )
    .unwrap();
    let o = w.wb(&["mysql", "use", "8.4.3"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("is older"), "{}", stderr(&o));
    assert!(dir.join(r"bin\mysqld.exe").is_file());
    let o = w.wb(&["mysql", "status"]);
    assert!(stdout(&o).contains("Version:  8.4.13.1"), "{}", stdout(&o));
}

#[test]
fn sites_are_simulated_then_applied_and_the_config_follows() {
    let w = world("cli-sites");
    let www = w.l.www_dir();
    std::fs::create_dir_all(www.join(r"blog\public")).unwrap();
    std::fs::create_dir_all(www.join("docs")).unwrap();
    let o = w.wb(&["php", "use", "8.4"]);
    assert!(o.status.success(), "{}", stderr(&o));

    let o = w.wb(&["site", "list"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(
        out.contains("blog.test") && out.contains("8.4.27 (active)"),
        "{out}"
    );
    assert!(out.contains("(not written yet)"), "{out}");

    // Simulated: nothing written.
    let o = w.wb(&["site", "set", "blog", "--php", "8.3"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("\"php\": \"8.3\""), "{out}");
    assert!(out.contains("+ sites/blog.conf"), "{out}");
    assert!(out.contains("Simulation"), "{out}");
    assert!(!w.l.sites_path().exists());
    assert!(!w.l.nginx_conf_dir().exists());

    // Applied: without Nginx installed, written but not tested.
    let o = w.wb(&["site", "set", "blog", "--php", "8.3", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("not tested"), "{}", stdout(&o));
    let conf = std::fs::read_to_string(w.l.nginx_conf_dir().join(r"sites\blog.conf")).unwrap();
    assert!(conf.contains("fastcgi_pass 127.0.0.1:9083;"), "{conf}");
    let hosts = std::fs::read_to_string(w.l.hosts_list()).unwrap();
    assert!(
        hosts.contains("blog.test\r\n") && hosts.contains("docs.test\r\n"),
        "{hosts}"
    );

    // A manual site, an invalid domain refused, then hide and roots.
    let elsewhere = w.t.path.join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("public")).unwrap();
    let root = elsewhere.to_string_lossy().into_owned();
    let o = w.wb(&["site", "add", "x", "--folder", &root, "--domain", "x.com"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("only .test and .localhost"),
        "{}",
        stderr(&o)
    );
    let o = w.wb(&[
        "site",
        "add",
        "x",
        "--folder",
        &root,
        "--listen",
        "127.0.0.1:8000",
        "--apply",
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    let conf = std::fs::read_to_string(w.l.nginx_conf_dir().join(r"sites\x.conf")).unwrap();
    assert!(conf.contains("/elsewhere/public\";"), "{conf}");
    assert!(
        conf.contains("listen 127.0.0.1:8000 default_server;"),
        "{conf}"
    );
    let o = w.wb(&["site", "hide", "docs", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("- sites/docs.conf"), "{}", stdout(&o));
    let o = w.wb(&["nginx", "config"]);
    assert!(
        stdout(&o).contains(r"etc\nginx: up to date"),
        "{}",
        stdout(&o)
    );
    let o = w.wb(&["nginx", "test"]);
    assert!(
        o.status.success() && stdout(&o).contains("not installed"),
        "{}",
        stdout(&o)
    );
}

#[test]
fn ssl_init_makes_the_ca_and_the_certificates_of_the_sites() {
    // Never the real certificate store: only init and renew (no trust).
    let w = world("cli-ssl");
    std::fs::create_dir_all(w.l.www_dir().join(r"blog\public")).unwrap();
    let o = w.wb(&["ssl", "init"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
    assert!(!w.l.ssl_ca_dir().exists());

    let o = w.wb(&["ssl", "init", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("CA made: Workbench Local CA ("), "{out}");
    assert!(out.contains("wb ssl trust --apply"), "{out}");
    assert!(w.l.ssl_sites_dir().join("blog.crt").is_file());
    assert!(w.l.ssl_sites_dir().join("_default.key").is_file());
    let conf = std::fs::read_to_string(w.l.nginx_conf_dir().join(r"sites\blog.conf")).unwrap();
    assert!(conf.contains("listen 127.0.0.1:443 ssl;"), "{conf}");
    assert!(conf.contains("/etc/ssl/sites/blog.crt\";"), "{conf}");

    let o = w.wb(&["ssl", "init", "--apply"]);
    assert!(stdout(&o).contains("CA already here"), "{}", stdout(&o));
    let o = w.wb(&["ssl", "renew"]);
    assert!(stdout(&o).contains("up to date"), "{}", stdout(&o));
    let o = w.wb(&["ssl", "renew", "blog", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        stdout(&o).contains("1 certificate(s) made"),
        "{}",
        stdout(&o)
    );
    let o = w.wb(&["ssl", "trust"]);
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
}

#[test]
fn clean_scan_and_run() {
    let w = world("cli-clean");
    let p = w.l.root.join(r"apps\app");
    std::fs::create_dir_all(p.join(r"node_modules\x")).unwrap();
    std::fs::write(p.join("package.json"), "{}").unwrap();
    std::fs::write(p.join("package-lock.json"), "{}").unwrap();
    std::fs::write(p.join(r"node_modules\x\index.js"), "x").unwrap();
    let q = w.l.root.join(r"apps\nolock");
    std::fs::create_dir_all(q.join(r"node_modules\y")).unwrap();
    std::fs::write(q.join("package.json"), "{}").unwrap();
    std::fs::write(q.join(r"node_modules\y\index.js"), "y").unwrap();
    let trash = w.t.path.join("trash").to_string_lossy().into_owned();

    let o = w.wb(&["clean", "scan", "--category", "deps"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("[x]") && out.contains("then: npm ci"), "{out}");
    assert!(out.contains("no lockfile: not marked"), "{out}");
    let o = w.wb(&["clean", "scan", "--category", "nope"]);
    assert!(!o.status.success());

    let o = w.wb(&["--trash-dir", &trash, "clean", "run", "--category", "deps"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        stdout(&o).contains("Simulation: nothing was removed"),
        "{}",
        stdout(&o)
    );
    assert!(p.join("node_modules").exists());

    let o = w.wb(&[
        "--trash-dir",
        &trash,
        "clean",
        "run",
        "--category",
        "deps",
        "--apply",
    ]);
    assert!(o.status.success(), "{}{}", stdout(&o), stderr(&o));
    assert!(!p.join("node_modules").exists());
    assert!(q.join("node_modules").exists(), "no lockfile: stays");
    assert!(stdout(&o).contains("npm ci"), "{}", stdout(&o));

    // --item: exactly that item (here the one without a lockfile).
    let o = w.wb(&["clean", "scan", "--category", "deps", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let id = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["path"].as_str().unwrap().contains("nolock"))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = w.wb(&[
        "--trash-dir",
        &trash,
        "clean",
        "run",
        "--item",
        &id,
        "--apply",
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(!q.join("node_modules").exists());

    let o = w.wb(&["clean", "scan", "--json"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["items"].is_array());
    assert!(w.l.cleanup_dir().join("last-scan.json").is_file());
}

#[test]
fn composer_available_install_simulation_and_migrate_without_a_phar() {
    let w = world("cli-composer");
    let server = w.t.path.join("server");
    workbench_core::testing::fake_composer_server(
        &server,
        &[("2.11.3", false), ("2.2.33", true)],
        &["2.10.3"],
    );
    let server_s = server.to_string_lossy().into_owned();
    let trash = w.t.path.join("trash").to_string_lossy().into_owned();
    let wbx = |args: &[&str]| {
        let mut a = vec![
            "--catalog-dir",
            server_s.as_str(),
            "--trash-dir",
            trash.as_str(),
        ];
        a.extend_from_slice(args);
        w.wb(&a)
    };
    let o = wbx(&["composer", "available"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out.contains("2.11.3"), "{out}");
    assert!(out.contains("2.2.33"), "{out}");
    assert!(out.contains("PHP 7.2.5+"), "{out}");
    assert!(out.contains("support until 2026-12-31"), "{out}");
    let o = wbx(&["composer", "install", "stable"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out.contains("Install Composer 2.11.3"), "{out}");
    assert!(out.contains("getcomposer.org"), "{out}");
    assert!(out.contains("Simulation: nothing was changed"), "{out}");
    assert!(!w.l.composer_dir().join("composer-2.11.3").exists());
    // A version the list does not have is still installable by its number.
    let o = wbx(&["composer", "install", "2.10.3"]);
    assert!(
        stdout(&o).contains("Install Composer 2.10.3"),
        "{}",
        stdout(&o)
    );
    // Nothing loose in this root: nothing to migrate.
    let o = wbx(&["composer", "migrate"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("Nothing to migrate"), "{}", stdout(&o));
    let o = wbx(&["composer", "info", "--json"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("\"standing\""), "{}", stdout(&o));
}

#[test]
fn git_available_install_simulation_and_repair_without_a_git() {
    let w = world("cli-git");
    let server = w.t.path.join("server");
    workbench_core::testing::fake_git_releases(
        &server,
        &[
            ("v2.56.1.windows.2", "2.56.1.2"),
            ("v2.56.1.windows.1", "2.56.1"),
        ],
        &[],
    );
    let server_s = server.to_string_lossy().into_owned();
    let trash = w.t.path.join("trash").to_string_lossy().into_owned();
    let wbx = |args: &[&str]| {
        let mut a = vec![
            "--catalog-dir",
            server_s.as_str(),
            "--trash-dir",
            trash.as_str(),
        ];
        a.extend_from_slice(args);
        w.wb(&a)
    };
    let o = wbx(&["git", "available"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out.contains("2.56.1.2"), "{out}");
    assert!(
        !out.contains("2.56.1 "),
        "only the newest is offered: {out}"
    );
    let o = wbx(&["git", "install"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out.contains("Install Git 2.56.1.2"), "{out}");
    assert!(out.contains("Authenticode"), "{out}");
    assert!(out.contains("Settings of Workbench"), "{out}");
    assert!(out.contains("Simulation: nothing was changed"), "{out}");
    assert!(
        !w.l.root
            .join(r"bin\git")
            .join("git-2.56.1.2-win-x64")
            .exists()
    );
    assert!(!w.l.git_config().exists(), "a simulation writes nothing");
    // No Git of Workbench: nothing to repair, and nothing to update.
    let o = wbx(&["git", "repair"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("not installed"), "{}", stdout(&o));
    let o = wbx(&["git", "update"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let o = wbx(&["git", "remove"]);
    assert!(!o.status.success(), "there is nothing to remove");
    let o = wbx(&["git", "list", "--json"]);
    assert!(o.status.success(), "{}", stderr(&o));
}

#[test]
fn git_ignore_and_ssh_use_a_profile_of_their_own_and_write_only_with_apply() {
    let w = world("cli-git-user");
    let home = w.t.path.join("home");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::write(
        home.join(".ssh").join("id_ed25519.pub"),
        "ssh-ed25519 AAAAC3Nza ada@example.com\n",
    )
    .unwrap();
    std::fs::write(home.join(".ssh").join("id_ed25519"), "PRIVATE-KEY-MATERIAL").unwrap();
    let h = home.to_string_lossy().into_owned();
    let wbh = |args: &[&str]| {
        let mut a = vec!["--home", h.as_str()];
        a.extend_from_slice(args);
        w.wb(&a)
    };
    let ignore = home.join(".config").join("git").join("ignore");

    // A simulation shows the diff and writes nothing.
    let o = wbh(&["git", "ignore", "add", ".idea/"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        out.contains(".idea/") && out.contains("Simulation"),
        "{out}"
    );
    assert!(!ignore.exists());
    let o = wbh(&["git", "ignore", "add", ".idea/", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(std::fs::read_to_string(&ignore).unwrap(), ".idea/\n");
    let o = wbh(&["git", "ignore", "show", "--json"]);
    assert!(stdout(&o).contains(".idea/"), "{}", stdout(&o));
    let o = wbh(&["git", "ignore", "remove", ".idea/", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(std::fs::read(&ignore).unwrap().is_empty());
    assert!(
        std::fs::read_dir(w.l.backup_dir()).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with("-git-ignore")),
        "the file was backed up before it was changed"
    );

    // The keys come from the public files; the private one is not shown.
    let o = wbh(&["git", "ssh", "list", "--json"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        out.contains("id_ed25519") && out.contains("ada@example.com"),
        "{out}"
    );
    assert!(!out.contains("PRIVATE-KEY"), "{out}");
    let o = wbh(&["git", "ssh", "copy", "id_ed25519"]);
    assert!(stdout(&o).starts_with("ssh-ed25519 "), "{}", stdout(&o));
    let o = wbh(&["git", "ssh", "copy", "known_hosts"]);
    assert!(!o.status.success());
    // A new key: the simulation prints the command, an existing name is refused.
    let o = wbh(&["git", "ssh", "new", "work", "--comment", "ada@example.com"]);
    let out = stdout(&o);
    assert!(
        o.status.success() && out.contains("ssh-keygen -t ed25519"),
        "{out}{}",
        stderr(&o)
    );
    assert!(!out.contains(" -N"), "{out}");
    let o = wbh(&["git", "ssh", "new", "id_ed25519", "--comment", "x"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("never overwrites"), "{}", stderr(&o));
    assert!(!home.join(".ssh").join("work").exists());

    // Without --home, a fake root gets a profile inside the root: the real
    // %USERPROFILE% is out of reach.
    let o = w.wb(&["git", "ignore", "show"]);
    let out = stdout(&o);
    assert!(o.status.success(), "{}", stderr(&o));
    let inside = w.l.root.join("tmp").join("home");
    assert!(out.contains(&*inside.to_string_lossy()), "{out}");
    // --home is only accepted together with --root.
    let o = Command::new(env!("CARGO_BIN_EXE_wb"))
        .args(["--home", &h, "git", "ignore", "show"])
        .output()
        .unwrap();
    assert!(!o.status.success());
}

#[test]
fn bun_and_deno_install_use_and_the_default_manager() {
    let w = world("wb-bun-deno");
    let server = w.t.path.join("server");
    workbench_core::testing::fake_bun_releases(&server, &["1.4.5", "1.3.9"]);
    workbench_core::testing::fake_deno_releases(&server, &["2.9.8"]);
    for (tool, line, what) in [("bun", "Bun 1.4", "1.4.5"), ("deno", "Deno 2.9", "2.9.8")] {
        let o = w.wb_offline(&[tool, "available", "--refresh"]);
        let out = stdout(&o);
        assert!(o.status.success(), "{}", stderr(&o));
        assert!(out.contains(line), "{out}");
        // Simulated by default; --apply installs.
        let o = w.wb_offline(&[tool, "install", "latest"]);
        let out = stdout(&o);
        assert!(
            out.contains(&format!("Install {line}")) || out.contains(what),
            "{out}"
        );
        assert!(out.contains("Simulation: nothing was changed"), "{out}");
    }
    assert!(!w.l.bun_dir().exists(), "nothing installed by a simulation");
    // The real program is not run here: a fake install stands for the apply.
    workbench_core::testing::fake_bun_install(&w.l, "1.4.5");
    let o = w.wb(&["bun", "use", "1.4"]);
    assert!(o.status.success(), "{}{}", stdout(&o), stderr(&o));
    assert!(w.l.bun_current_link().is_dir());

    // The default manager: Bun is installed now, Yarn is not.
    let o = w.wb(&["node", "manager"]);
    assert!(
        stdout(&o).contains("Default package manager: Automatic"),
        "{}",
        stdout(&o)
    );
    assert!(stdout(&o).contains("Installed: npm"), "{}", stdout(&o));
    let o = w.wb(&["node", "manager", "yarn", "--apply"]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("yarn is not installed"),
        "{}",
        stderr(&o)
    );
    let o = w.wb(&["node", "manager", "bun"]);
    assert!(
        stdout(&o).contains("Simulation: nothing was changed"),
        "{}",
        stdout(&o)
    );
    assert_eq!(
        workbench_core::projects::manager::chosen_default(&w.l),
        None,
        "simulated"
    );
    let o = w.wb(&["node", "manager", "bun", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        workbench_core::projects::manager::chosen_default(&w.l),
        Some(workbench_core::appsettings::PackageManager::Bun)
    );
    let o = w.wb(&["node", "manager", "auto", "--apply"]);
    assert!(o.status.success());
    assert_eq!(
        workbench_core::projects::manager::chosen_default(&w.l),
        None
    );
}

/// A new root, with nothing in `bin`: nothing is wrong with it (phase 23).
#[test]
fn an_empty_root_has_no_errors() {
    let t = TestDir::new("cli-empty");
    let l = t.layout();
    let k = TestKey::new("cli-empty");
    workbench_core::root::ensure_structure(&l).unwrap();
    k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    k.set_system_path(r"C:\Windows\System32;C:\Windows", ValueKind::ExpandSz);
    let w = World { t, l, k };

    for args in [
        &["php", "list"][..],
        &["site", "list"],
        &["service", "list"],
        &["integrate"],
        &["doctor"],
    ] {
        let o = w.wb(args);
        assert!(o.status.success(), "{args:?}: {}{}", stdout(&o), stderr(&o));
    }

    // Nothing to be current: it says why, not "run use".
    let o = w.wb(&["php", "current"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("not installed"), "{}", stderr(&o));

    let o = w.wb(&["doctor", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let findings = v.as_array().or_else(|| v["findings"].as_array());
    assert!(findings.is_some(), "{v:#}");
    let errors: Vec<_> = findings
        .unwrap()
        .iter()
        .filter(|f| f["severity"] == "error")
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    drop(w.t);
}

/// `wb setup` on a new root: the simulation says what would be done and
/// changes nothing (phase 23).
#[test]
fn setup_of_an_empty_root_is_simulated() {
    let t = TestDir::new("cli-setup");
    let l = t.layout();
    let k = TestKey::new("cli-setup");
    k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    k.set_system_path(r"C:\Windows\System32;C:\Windows", ValueKind::ExpandSz);
    let empty = t.path.join("catalog");
    std::fs::create_dir_all(&empty).unwrap();
    let w = World { t, l, k };

    let o = w.wb(&[
        "--catalog-dir",
        empty.to_str().unwrap(),
        "setup",
        "--stack",
        "composer,yarn,postgis",
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    for text in [
        "+ php was added: composer needs it",
        "+ node was added: yarn needs it",
        "+ postgresql was added: postgis needs it",
        "Administrator: never asked on a test root.",
        "Simulation",
    ] {
        assert!(out.contains(text), "{text}: {out}");
    }
    assert!(!w.l.staging_dir().join("setup.json").exists());
    assert!(!w.l.root.join(r"data\settings.json").exists());

    let o = w.wb(&["setup", "--resume"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("no stopped setup"), "{}", stderr(&o));
    drop(w.t);
}

/// `wb export` and `wb import` of a test root (phase 23): the file is new,
/// the import is simulated without --apply and a hostile file is refused.
#[test]
fn export_and_import_of_the_settings() {
    let t = TestDir::new("cli-transfer");
    let l = t.layout();
    let k = TestKey::new("cli-transfer");
    k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    k.set_system_path(r"C:\Windows\System32;C:\Windows", ValueKind::ExpandSz);
    std::fs::create_dir_all(l.root.join("data")).unwrap();
    std::fs::write(l.settings_path(), r#"{"schemaVersion":1,"language":"en"}"#).unwrap();
    let file = t.path.join("export.json");
    let file = file.to_str().unwrap();
    let w = World { t, l, k };

    let o = w.wb(&["export", file]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("passwords, keys"), "{}", stdout(&o));
    let o = w.wb(&["export", file]);
    assert!(!o.status.success(), "never overwritten");

    std::fs::write(w.l.settings_path(), r#"{"schemaVersion":1}"#).unwrap();
    let o = w.wb(&["import", file, "--part", "app"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(
        out.contains("settings.json") && out.contains("Simulation"),
        "{out}"
    );
    let left = std::fs::read_to_string(w.l.settings_path()).unwrap();
    assert!(!left.contains("language"), "{left}");

    let o = w.wb(&["import", file, "--part", "app", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let now = std::fs::read_to_string(w.l.settings_path()).unwrap();
    assert!(now.contains("\"en\""), "{now}");

    let hostile = w.t.path.join("hostile.json");
    std::fs::write(
        &hostile,
        r#"{"format":"workbench-settings","version":1,"php":{"profile":{"settings":{"auto_prepend_file":"x"}}}}"#,
    )
    .unwrap();
    let o = w.wb(&["import", hostile.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("import-profile-refused"),
        "{}",
        stderr(&o)
    );
}

/// `wb root` on a root that was moved (phase 23): the status says it, the
/// repair is simulated without --apply and can be undone.
#[test]
fn root_status_repair_and_undo_of_a_moved_root() {
    let t = TestDir::new("cli-root");
    let k = TestKey::new("cli-root");
    let l = Layout::new(t.path.join("new"));
    k.set_user_path(r"C:\old-wb\bin\wb", ValueKind::ExpandSz);
    k.set_system_path(r"C:\Windows", ValueKind::ExpandSz);
    std::fs::create_dir_all(l.data_dir()).unwrap();
    std::fs::write(
        l.sites_path()
            .parent()
            .map(|d| {
                std::fs::create_dir_all(d).unwrap();
                l.sites_path()
            })
            .unwrap(),
        r#"{"roots":["C:/old-wb/www"]}"#,
    )
    .unwrap();
    std::fs::write(
        l.data_dir().join("root.json"),
        r#"{"schemaVersion":1,"path":"C:\\old-wb","machine":"","user":""}"#,
    )
    .unwrap();
    let w = World { t, l, k };

    let o = w.wb(&["root", "status"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("moved from"), "{}", stdout(&o));
    let o = w.wb(&["doctor", "--json"]);
    assert!(stdout(&o).contains("root-moved"), "{}", stdout(&o));
    let o = w.wb(&["root", "repair"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("Simulation"), "{}", stdout(&o));
    let sites = || std::fs::read_to_string(w.l.sites_path()).unwrap();
    assert!(sites().contains("old-wb"));

    let o = w.wb(&["root", "repair", "--apply"]);
    assert!(o.status.success(), "{}{}", stdout(&o), stderr(&o));
    assert!(!sites().contains("old-wb"), "{}", sites());
    let out = stdout(&o);
    let dir = out
        .split("--undo \"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let o = w.wb(&["root", "repair", "--undo", dir, "--apply"]);
    assert!(o.status.success(), "{}{}", stdout(&o), stderr(&o));
    assert!(sites().contains("old-wb"));
}

#[test]
fn self_update_is_shown_and_simulated_from_a_folder() {
    let w = world("cli-self");
    let hub = w.t.path.join("hub");
    let hub_arg = hub.to_string_lossy().into_owned();
    let wb = |args: &[&str]| w.wb(&[&["--update-dir", hub_arg.as_str(), "self"], args].concat());
    workbench_core::testing::fake_workbench_releases(&hub, &["v99.0.0-rc.1", "v98.0.0", "v0.1.0"]);

    // Read-only, and nobody is asked without --refresh.
    let o = wb(&["status"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(stdout(&o).contains("not asked yet"), "{}", stdout(&o));
    let o = wb(&["status", "--refresh", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(v["available"]["version"], "98.0.0");
    assert_eq!(v["auto"], false);
    assert_eq!(v["channel"], "stable");
    assert!(v["rollback"].is_null() && v["pending"].is_null());

    // Simulated: the notes, and nothing on disk.
    let o = wb(&["update"]);
    assert!(stdout(&o).contains("-> 98.0.0"), "{}", stdout(&o));
    assert!(stdout(&o).contains("what is new in 98.0.0"));
    assert!(stdout(&o).contains("Simulation"));
    let o = wb(&["update", "--pre"]);
    assert!(stdout(&o).contains("-> 99.0.0-rc.1"), "{}", stdout(&o));
    assert!(!w.l.staging_dir().exists() && !w.l.backup_dir().exists());
    // Never an older one, and only the wb of the root may apply.
    let o = wb(&["update", "0.1.0"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("is not newer"), "{}", stderr(&o));
    let o = wb(&["update", "--apply"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("this wb is"), "{}", stderr(&o));
    let o = wb(&["rollback"]);
    assert!(stdout(&o).contains("no executables of an older"));

    // The settings, written only with --apply.
    let o = wb(&["config", "--channel", "pre", "--auto", "on"]);
    assert!(stdout(&o).contains("stable -> pre") && stdout(&o).contains("Simulation"));
    assert!(!w.l.settings_path().exists());
    let o = wb(&["config", "--channel", "pre", "--auto", "on", "--apply"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let o = wb(&["status", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(v["available"]["version"], "99.0.0-rc.1");

    // A test root never asks GitHub.
    let o = w.wb(&["self", "status", "--refresh"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("--update-dir"), "{}", stderr(&o));
}
