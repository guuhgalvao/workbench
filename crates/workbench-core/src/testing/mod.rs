//! Test fixtures: temporary folders, fake PHP builds and fake registry keys.
//!
//! Compiled only for tests and with the `testing` feature (used by the `wb`
//! tests). Nothing here touches `C:\workbench` or the real environment keys.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS};

use crate::layout::Layout;
use crate::platform::env::{EnvKey, EnvValue, TEST_KEY_PREFIX, ValueKind};

mod builds;
mod runtimes;
mod tools;
pub use builds::{FakePhp, builtins_for, fake_catalog, fake_php_zip, template_for, write_zip};
pub use runtimes::{
    fake_bun_install, fake_bun_releases, fake_cli_install, fake_deno_install, fake_deno_releases,
};
pub use tools::{
    FakeTool, assert_package_owner, fake_adoptium, fake_cloudflared_releases, fake_composer_server,
    fake_git_releases, fake_java_install, fake_mailpit_install, fake_mailpit_releases,
    fake_mysql_install, fake_mysql_server, fake_nginx_install, fake_nginx_server, fake_node_dist,
    fake_node_install, fake_pnpm_install, fake_pnpm_releases, fake_postgres_install,
    fake_postgres_server, fake_python_install, fake_python_releases, fake_sqlite_exe,
    fake_sqlite_install, fake_sqlite_server, fake_uv_releases, fake_workbench_exe,
    fake_workbench_releases, fake_yarn_install, fake_yarn_registry, java_zip_entries,
    mysql_zip_entries, nginx_zip_entries, node_zip_entries, postgres_zip_entries, python_entries,
    write_tar_gz,
};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn unique(tag: &str) -> String {
    format!(
        "{tag}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// A temporary folder removed on drop. Junctions inside are removed as links
/// first, so their targets are never walked.
pub struct TestDir {
    pub path: PathBuf,
}

impl TestDir {
    pub fn new(tag: &str) -> Self {
        let path = std::env::temp_dir()
            .join("workbench-tests")
            .join(unique(tag));
        fs::create_dir_all(&path).expect("create test dir");
        TestDir { path }
    }

    /// A Workbench root inside this folder, with `bin\php` created.
    pub fn layout(&self) -> Layout {
        let l = Layout::new(self.path.join("root"));
        fs::create_dir_all(l.php_dir()).expect("create bin\\php");
        l
    }
}

fn remove_links(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if crate::platform::junction::is_reparse_point(&p) {
            let _ = fs::remove_dir(&p);
        } else if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            remove_links(&p);
        }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        // The PEP 514 keys of a test root live under Software\WorkbenchTest.
        let _ = crate::tools::pep514::clear(&Layout::new(self.path.join("root")));
        remove_links(&self.path);
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Template used for the fake php.ini files (not taken from a real build).
pub const FAKE_INI: &str = include_str!("../../tests/fixtures/php.ini-test");

/// Synthetic `php.ini-development` (layout of the real templates).
pub const TEMPLATE_INI: &str = include_str!("../../tests/fixtures/php.ini-development-test");

/// Trimmed copies of the real `releases.json`, `archives` listing and one
/// SPDX file (for [`crate::install::download::DirFetcher`]).
pub const CATALOG_FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/catalog");

/// The profile of the repository (`docs/spec/profile.json`).
pub const REPO_PROFILE: &str = include_str!("../../../../docs/spec/profile.json");

/// Creates a fake build folder: empty `php.exe`, the NTS core DLL and `ext`.
/// Writes `php.ini` when `ini` is given.
pub fn fake_build(layout: &Layout, name: &str, ini: Option<&str>) -> PathBuf {
    let dir = layout.php_dir().join(name);
    fs::create_dir_all(dir.join("ext")).expect("create build dir");
    fs::write(dir.join("php.exe"), b"").expect("write php.exe");
    let core = if name.starts_with("php-7.") {
        "php7.dll"
    } else {
        "php8.dll"
    };
    fs::write(dir.join(core), b"").expect("write core dll");
    if let Some(ini) = ini {
        fs::write(dir.join("php.ini"), ini).expect("write php.ini");
    }
    dir
}

/// Writes the repository profile to `etc\php\profile.json` of the layout.
pub fn install_profile(layout: &Layout) -> PathBuf {
    let p = layout.profile_path();
    fs::create_dir_all(p.parent().expect("parent")).expect("create etc\\php");
    fs::write(&p, REPO_PROFILE).expect("write profile");
    p
}

/// Fake environment keys: `HKCU\Software\WorkbenchTest\<tag>-<pid>-<n>\Environment`
/// and `...\SystemEnvironment`. The whole `<tag>-<pid>-<n>` key is deleted on drop.
pub struct TestKey {
    pub base: String,
}

impl TestKey {
    pub fn new(tag: &str) -> Self {
        let base = format!("{TEST_KEY_PREFIX}{}", unique(tag));
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for sub in ["Environment", "SystemEnvironment"] {
            // Another test may delete the empty `Software\WorkbenchTest`
            // parent (see `Drop`) while this one is creating its path:
            // retry a few times instead of failing.
            let path = format!(r"{base}\{sub}");
            let mut attempt = 0;
            while let Err(e) = hkcu.create_subkey(&path) {
                attempt += 1;
                assert!(attempt < 10, "create test key {path}: {e}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        TestKey { base }
    }

    pub fn user(&self) -> EnvKey {
        EnvKey::test(&format!(r"{}\Environment", self.base)).expect("test key")
    }

    pub fn system(&self) -> EnvKey {
        EnvKey::test(&format!(r"{}\SystemEnvironment", self.base)).expect("test key")
    }

    /// `HKCU\...` form, as the CLI flags accept it.
    pub fn user_arg(&self) -> String {
        format!(r"HKCU\{}\Environment", self.base)
    }

    pub fn system_arg(&self) -> String {
        format!(r"HKCU\{}\SystemEnvironment", self.base)
    }

    pub fn set_user_path(&self, raw: &str, kind: ValueKind) {
        crate::platform::env::write(
            &self.user(),
            "Path",
            &EnvValue {
                kind,
                raw: raw.into(),
            },
        )
        .expect("write fake user PATH");
    }

    /// Writes the fake system PATH (a HKCU key, so no admin is needed).
    pub fn set_system_path(&self, raw: &str, kind: ValueKind) {
        crate::platform::env::write(
            &self.system(),
            "Path",
            &EnvValue {
                kind,
                raw: raw.into(),
            },
        )
        .expect("write fake system PATH");
    }

    /// Writes any value of the fake user environment.
    pub fn set_user_value(&self, name: &str, raw: &str, kind: ValueKind) {
        crate::platform::env::write(
            &self.user(),
            name,
            &EnvValue {
                kind,
                raw: raw.into(),
            },
        )
        .expect("write fake user value");
    }

    /// Deletes a value of the fake user environment (no error if absent).
    pub fn remove_user_value(&self, name: &str) {
        crate::platform::env::remove(&self.user(), name).expect("remove fake user value");
    }

    pub fn set_dword(&self, name: &str, value: u32) {
        let k = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(format!(r"{}\Environment", self.base), KEY_ALL_ACCESS)
            .expect("open test key");
        k.set_value(name, &value).expect("set dword");
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        // Only ever delete under Software\WorkbenchTest\.
        if !self.base.starts_with(TEST_KEY_PREFIX) || self.base.len() <= TEST_KEY_PREFIX.len() {
            return;
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(&self.base);
        // Remove the parent too when no other test is using it.
        let _ = hkcu.delete_subkey(TEST_KEY_PREFIX.trim_end_matches('\\'));
    }
}
