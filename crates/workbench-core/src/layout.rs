//! Folder layout of a Workbench root (`C:\workbench` in production).
//!
//! Every path the crate touches is derived from the root, so tests can point
//! the whole crate at a temporary folder.

use std::path::{Path, PathBuf};

/// The default root, the recommended place (phase 23: any root is allowed).
pub const DEFAULT_ROOT: &str = r"C:\workbench";

/// Paths inside a Workbench root.
///
/// A layout is a **test** layout unless [`crate::root`] built it as a real
/// one (phase 23, 11/12/2026): `Layout::new` never makes a real root, so a
/// forgotten flag cannot reach the real registry, Git, SSH, PowerShell
/// profile, PEP 514 or `hosts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub root: PathBuf,
    real: bool,
}

impl Layout {
    /// A test root (the default for every layout built by hand).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Layout {
            root: root.into(),
            real: false,
        }
    }

    /// A real root: only [`crate::root`] calls this.
    pub(crate) fn real(root: impl Into<PathBuf>) -> Self {
        Layout {
            root: root.into(),
            real: true,
        }
    }

    /// The same kind of root at another path (where this one was before).
    pub(crate) fn at(&self, root: impl Into<PathBuf>) -> Self {
        Layout {
            root: root.into(),
            real: self.real,
        }
    }

    /// True for a root the user really works in; false for a test root.
    /// Everything that reaches outside the root (the user registry, the
    /// Git and SSH files, the PowerShell profile, the PEP 514 key, the
    /// `hosts` file, the DNS rule) asks this.
    pub fn is_real(&self) -> bool {
        self.real
    }

    /// `Workbench.exe`: the tray app (what "Start with Windows" starts).
    pub fn workbench_exe(&self) -> PathBuf {
        self.root.join("Workbench.exe")
    }

    /// `bin\php`: one folder per PHP build, plus the `current` junction.
    pub fn php_dir(&self) -> PathBuf {
        self.root.join(r"bin\php")
    }

    /// `bin\php\current`: junction to the active build (fixed entry in the user PATH).
    pub fn current_link(&self) -> PathBuf {
        self.php_dir().join("current")
    }

    /// `bin\composer`.
    pub fn composer_dir(&self) -> PathBuf {
        self.root.join(r"bin\composer")
    }

    /// `etc\shell\hook.ps1`: the script of the terminal hook (phase 22).
    pub fn shell_hook(&self) -> PathBuf {
        self.root.join(r"etc\shell\hook.ps1")
    }

    /// `bin\wb`: home of `wb.exe` (an entry of the integration).
    pub fn wb_dir(&self) -> PathBuf {
        self.root.join(r"bin\wb")
    }

    /// `bin\git\current\cmd`: where `git.exe` is found (phase 18, an entry
    /// of the integration, right after `bin\wb`).
    pub fn git_cmd_dir(&self) -> PathBuf {
        self.root.join(r"bin\git\current\cmd")
    }

    /// `etc\git`: the Git configuration that is Workbench's.
    pub fn git_etc_dir(&self) -> PathBuf {
        self.root.join(r"etc\git")
    }

    /// `etc\git\gitconfig`: the system-level Git configuration of Workbench,
    /// included by the `etc\gitconfig` of the installed Git so it survives
    /// updates.
    pub fn git_config(&self) -> PathBuf {
        self.git_etc_dir().join("gitconfig")
    }

    /// `data\composer`: the value of `COMPOSER_HOME`.
    pub fn composer_home(&self) -> PathBuf {
        self.data_dir().join("composer")
    }

    /// `data\composer\vendor\bin`: global Composer packages.
    pub fn composer_vendor_bin(&self) -> PathBuf {
        self.composer_home().join(r"vendor\bin")
    }

    /// `bin\node`: one folder per Node version (`node-v<x.y.z>-win-x64`),
    /// plus the `current` junction.
    pub fn node_dir(&self) -> PathBuf {
        self.root.join(r"bin\node")
    }

    /// `bin\node\current`: junction to the active Node version.
    pub fn node_current_link(&self) -> PathBuf {
        self.node_dir().join("current")
    }

    /// `bin\pnpm`: one folder per pnpm version, plus the `current` junction.
    pub fn pnpm_dir(&self) -> PathBuf {
        self.root.join(r"bin\pnpm")
    }

    /// `bin\pnpm\current`: junction to the active pnpm version.
    pub fn pnpm_current_link(&self) -> PathBuf {
        self.pnpm_dir().join("current")
    }

    /// `data\pnpm`: `PNPM_HOME` (global packages, their shims and the store).
    pub fn pnpm_home(&self) -> PathBuf {
        self.data_dir().join("pnpm")
    }

    /// `data\pnpm\bin`: the shims of the global pnpm packages (pnpm 11+ puts
    /// them in `PNPM_HOME\bin`); an entry of the integration.
    pub fn pnpm_global_bin(&self) -> PathBuf {
        self.pnpm_home().join("bin")
    }

    /// `data\pnpm\cache`: the pnpm metadata cache (`cacheDir`).
    pub fn pnpm_cache(&self) -> PathBuf {
        self.pnpm_home().join("cache")
    }

    /// `data\pnpm\state`: the pnpm machine state (`stateDir`).
    pub fn pnpm_state(&self) -> PathBuf {
        self.pnpm_home().join("state")
    }

    /// `data\npm\cache`: the npm cache of every Node version.
    pub fn npm_cache(&self) -> PathBuf {
        self.data_dir().join(r"npm\cache")
    }

    /// `bin\yarn`: one folder per Yarn version (`yarn-<v>`, the npm package
    /// without its `package\` root), the `current` junction and the fixed
    /// launchers `yarn.cmd`, `yarnpkg.cmd` and `yarn` (phase 19); an entry
    /// of the integration.
    pub fn yarn_dir(&self) -> PathBuf {
        self.root.join(r"bin\yarn")
    }

    /// `data\yarn`: the folders of the Workbench Yarn, set by the launcher
    /// for each run (`YARN_PREFIX` of Yarn 1).
    pub fn yarn_home(&self) -> PathBuf {
        self.data_dir().join("yarn")
    }

    /// `data\yarn\bin`: the programs of `yarn global add` (Yarn 1); an entry
    /// of the integration.
    pub fn yarn_global_bin(&self) -> PathBuf {
        self.yarn_home().join("bin")
    }

    /// `data\yarn\cache`: `YARN_CACHE_FOLDER` of Yarn 1.
    pub fn yarn_cache(&self) -> PathBuf {
        self.yarn_home().join("cache")
    }

    /// `data\yarn\global`: `YARN_GLOBAL_FOLDER` of Yarn 1 (the global packages).
    pub fn yarn_global(&self) -> PathBuf {
        self.yarn_home().join("global")
    }

    /// `data\yarn\berry`: `YARN_GLOBAL_FOLDER` of Yarn 2+ (its global cache
    /// is `berry\cache`).
    pub fn yarn_berry(&self) -> PathBuf {
        self.yarn_home().join("berry")
    }

    /// `bin\python`: one folder per Python version
    /// (`python-<x.y.z>-win-x64`), the `current` junction and one junction
    /// per line (`3.13`), phase 14.
    pub fn python_dir(&self) -> PathBuf {
        self.root.join(r"bin\python")
    }

    /// `bin\python\current`: junction to the active Python version.
    pub fn python_current_link(&self) -> PathBuf {
        self.python_dir().join("current")
    }

    /// `bin\python\current\Scripts`: `pip` and the console scripts of the
    /// active version (an entry of the integration).
    pub fn python_scripts(&self) -> PathBuf {
        self.python_current_link().join("Scripts")
    }

    /// `data\python\pip-cache`: `PIP_CACHE_DIR`.
    pub fn pip_cache(&self) -> PathBuf {
        self.data_dir().join(r"python\pip-cache")
    }

    /// `data\python\user`: `PYTHONUSERBASE` (`pip install --user`).
    pub fn python_user_base(&self) -> PathBuf {
        self.data_dir().join(r"python\user")
    }

    /// `bin\bun`: one folder per Bun version, plus the `current` junction.
    pub fn bun_dir(&self) -> PathBuf {
        self.root.join(r"bin\bun")
    }

    /// `bin\bun\current`: junction to the active Bun version.
    pub fn bun_current_link(&self) -> PathBuf {
        self.bun_dir().join("current")
    }

    /// `data\bun`: `BUN_INSTALL` (the global packages, their programs and
    /// the cache).
    pub fn bun_home(&self) -> PathBuf {
        self.data_dir().join("bun")
    }

    /// `data\bun\bin`: the programs of `bun add -g`; an entry of the user PATH.
    pub fn bun_global_bin(&self) -> PathBuf {
        self.bun_home().join("bin")
    }

    /// `data\bun\install\cache`: the cache of `bun install` (under `BUN_INSTALL`).
    pub fn bun_cache(&self) -> PathBuf {
        self.bun_home().join(r"install\cache")
    }

    /// `bin\deno`: one folder per Deno version, plus the `current` junction.
    pub fn deno_dir(&self) -> PathBuf {
        self.root.join(r"bin\deno")
    }

    /// `bin\deno\current`: junction to the active Deno version.
    pub fn deno_current_link(&self) -> PathBuf {
        self.deno_dir().join("current")
    }

    /// `data\deno`: `DENO_INSTALL_ROOT`.
    pub fn deno_home(&self) -> PathBuf {
        self.data_dir().join("deno")
    }

    /// `data\deno\bin`: the programs of `deno install -g`; an entry of the
    /// user PATH.
    pub fn deno_global_bin(&self) -> PathBuf {
        self.deno_home().join("bin")
    }

    /// `data\deno\cache`: `DENO_DIR` (the module cache).
    pub fn deno_cache(&self) -> PathBuf {
        self.deno_home().join("cache")
    }

    /// `bin\java`: one folder per JDK version, plus the `current` junction.
    pub fn java_dir(&self) -> PathBuf {
        self.root.join(r"bin\java")
    }

    /// `bin\java\current`: junction to the active JDK (`JAVA_HOME`).
    pub fn java_current_link(&self) -> PathBuf {
        self.java_dir().join("current")
    }

    /// `bin\java\current\bin`: `java`, `javac`; an entry of the user PATH.
    pub fn java_bin(&self) -> PathBuf {
        self.java_current_link().join("bin")
    }

    /// `bin\uv`: one folder per uv version, plus the `current` junction.
    pub fn uv_dir(&self) -> PathBuf {
        self.root.join(r"bin\uv")
    }

    /// `bin\uv\current`: junction to the active uv version.
    pub fn uv_current_link(&self) -> PathBuf {
        self.uv_dir().join("current")
    }

    /// `data\uv\cache`: `UV_CACHE_DIR`.
    pub fn uv_cache(&self) -> PathBuf {
        self.data_dir().join(r"uv\cache")
    }

    /// `data\uv\python`: `UV_PYTHON_INSTALL_DIR` (unused: uv downloads no
    /// Python).
    pub fn uv_python_dir(&self) -> PathBuf {
        self.data_dir().join(r"uv\python")
    }

    /// `data\uv\tools`: `UV_TOOL_DIR`.
    pub fn uv_tool_dir(&self) -> PathBuf {
        self.data_dir().join(r"uv\tools")
    }

    /// `data\uv\bin`: `UV_TOOL_BIN_DIR`, the programs of `uv tool install`
    /// (an entry of the integration).
    pub fn uv_tool_bin(&self) -> PathBuf {
        self.data_dir().join(r"uv\bin")
    }

    /// `bin\mysql`: one folder per MySQL version (`mysql-<x.y.z[.u]>-winx64`),
    /// plus the `current` junction.
    pub fn mysql_dir(&self) -> PathBuf {
        self.root.join(r"bin\mysql")
    }

    /// `bin\mysql\current`: junction to the MySQL version the service runs.
    pub fn mysql_current_link(&self) -> PathBuf {
        self.mysql_dir().join("current")
    }

    /// `bin\mysql\current\bin`: `mysql`, `mysqldump`, `mysqladmin` (an entry
    /// of the integration).
    pub fn mysql_client_bin(&self) -> PathBuf {
        self.mysql_current_link().join("bin")
    }

    /// `data\mysql\<series>` (`8.4`): the data of a MySQL series, apart from
    /// the binaries, so a new patch keeps them.
    pub fn mysql_data_dir(&self, series: &str) -> PathBuf {
        self.data_dir().join("mysql").join(series)
    }

    /// `etc\mysql\my.ini`: generated by Workbench.
    pub fn mysql_ini(&self) -> PathBuf {
        self.root.join(r"etc\mysql\my.ini")
    }

    /// `tmp\mysql`: the `tmpdir` of the server.
    pub fn mysql_tmp(&self) -> PathBuf {
        self.tmp_dir().join("mysql")
    }

    /// `bin\postgresql`: one folder per PostgreSQL version
    /// (`postgresql-<x.y>-windows-x64`), plus the `current` junction (phase 12).
    pub fn postgres_dir(&self) -> PathBuf {
        self.root.join(r"bin\postgresql")
    }

    /// `bin\postgresql\current`: junction to the version the service runs.
    pub fn postgres_current_link(&self) -> PathBuf {
        self.postgres_dir().join("current")
    }

    /// `bin\postgresql\current\bin`: `psql`, `pg_dump`, `pg_restore` (an
    /// entry of the integration).
    pub fn postgres_client_bin(&self) -> PathBuf {
        self.postgres_current_link().join("bin")
    }

    /// `data\postgresql\<major>` (`18`): the cluster of a major version,
    /// apart from the binaries, so a new minor keeps it.
    pub fn postgres_data_dir(&self, major: u32) -> PathBuf {
        self.data_dir().join("postgresql").join(major.to_string())
    }

    /// `bin\mailpit`: one folder per Mailpit version, plus `current`.
    pub fn mailpit_dir(&self) -> PathBuf {
        self.root.join(r"bin\mailpit")
    }

    /// `bin\mailpit\current`: junction to the Mailpit version the service runs.
    pub fn mailpit_current_link(&self) -> PathBuf {
        self.mailpit_dir().join("current")
    }

    /// `data\mailpit`: the messages (`mailpit.db`).
    pub fn mailpit_data(&self) -> PathBuf {
        self.data_dir().join("mailpit")
    }

    /// `data\cloudflared`: the home folder of the tunnels (phase 13), so
    /// nothing goes to `%USERPROFILE%\.cloudflared`.
    pub fn cloudflared_home(&self) -> PathBuf {
        self.data_dir().join("cloudflared")
    }

    /// `bin\nginx`: the Nginx versions (phase 9).
    pub fn nginx_dir(&self) -> PathBuf {
        self.root.join(r"bin\nginx")
    }

    /// `bin\nginx\current`: the version the service runs.
    pub fn nginx_current_link(&self) -> PathBuf {
        self.nginx_dir().join("current")
    }

    /// `data\logs`: one `<service>.log` per service, rotated.
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir().join("logs")
    }

    /// `data\logs\php_errors.log`: the `error_log` of the PHP profile.
    pub fn php_error_log(&self) -> PathBuf {
        self.logs_dir().join("php_errors.log")
    }

    /// `data\logs\workbench-window.log`: when the window opened and painted.
    pub fn window_log(&self) -> PathBuf {
        self.logs_dir().join("workbench-window.log")
    }

    /// `data\secrets`: values protected by the Windows DPAPI of the user.
    pub fn secrets_dir(&self) -> PathBuf {
        self.data_dir().join("secrets")
    }

    /// `nvm`: the nvm-windows folder of before phase 7 (moved to `_archive`).
    pub fn nvm_dir(&self) -> PathBuf {
        self.root.join("nvm")
    }

    /// `nodejs`: the nvm-windows symlink of before phase 7.
    pub fn nvm_symlink(&self) -> PathBuf {
        self.root.join("nodejs")
    }

    /// `_archive`: what was taken out of use (never deleted).
    pub fn archive_dir(&self) -> PathBuf {
        self.root.join("_archive")
    }

    /// `bin\sqlite\current` (phase 21): the SQLite tools, in the user PATH.
    pub fn sqlite_current_link(&self) -> PathBuf {
        self.root.join(r"bin\sqlite\current")
    }

    /// `data\webview2`: WebView2 user data folder of the app.
    pub fn webview_dir(&self) -> PathBuf {
        self.data_dir().join("webview2")
    }

    /// The user PATH entries that "integrate this PC", in the order they are
    /// added: `bin\php\current`, `bin\composer`, `data\composer\vendor\bin`,
    /// `bin\wb`, then (phase 7) `bin\pnpm\current`, `bin\node\current` and
    /// `data\pnpm\bin`. The managed pnpm comes before Node, so it wins over a
    /// `pnpm.cmd` installed with `npm i -g pnpm`; the pnpm global shims
    /// (`PNPM_HOME\bin`) come after. Phase 8: `bin\mysql\current\bin` (the
    /// MySQL clients; Mailpit is not in the PATH). Phase 12:
    /// `bin\postgresql\current\bin` (the PostgreSQL clients). Phase 14:
    /// `bin\python\current`, `bin\python\current\Scripts`, `bin\uv\current`
    /// and `data\uv\bin`, all before the aliases of `WindowsApps`. Phase 19:
    /// `bin\yarn` (the launchers, before Node and its Corepack) and
    /// `data\yarn\bin` (the global programs of Yarn 1). Phase 20:
    /// `bin\java\current\bin`. Phase 21: `bin\sqlite\current`.
    pub fn integration_entries(&self) -> Vec<PathBuf> {
        vec![
            self.current_link(),
            self.composer_dir(),
            self.composer_vendor_bin(),
            self.wb_dir(),
            self.git_cmd_dir(),
            self.yarn_dir(),
            self.pnpm_current_link(),
            self.node_current_link(),
            self.pnpm_global_bin(),
            self.yarn_global_bin(),
            self.bun_current_link(),
            self.bun_global_bin(),
            self.deno_current_link(),
            self.deno_global_bin(),
            self.python_current_link(),
            self.python_scripts(),
            self.uv_current_link(),
            self.uv_tool_bin(),
            self.java_bin(),
            self.mysql_client_bin(),
            self.postgres_client_bin(),
            self.sqlite_current_link(),
        ]
    }

    /// User PATH entries of an earlier integration that are no longer used,
    /// with the entry that takes their place: `data\pnpm` -> `data\pnpm\bin`
    /// (phase 7 until 2026-11-20; pnpm 12 puts the global shims in
    /// `PNPM_HOME\bin`). Integrating replaces them in place; disconnecting
    /// removes them.
    pub fn obsolete_integration_entries(&self) -> Vec<(PathBuf, PathBuf)> {
        vec![(self.pnpm_home(), self.pnpm_global_bin())]
    }

    /// `etc\php\profile.json`: source of truth for extensions and settings.
    pub fn profile_path(&self) -> PathBuf {
        self.root.join(r"etc\php\profile.json")
    }

    /// `etc\php\overrides`: one `<build folder>.json` per build with its own
    /// settings and extensions (a layer over the profile).
    pub fn overrides_dir(&self) -> PathBuf {
        self.root.join(r"etc\php\overrides")
    }

    /// `data\settings.json`: settings of the app (the accent color).
    pub fn settings_path(&self) -> PathBuf {
        self.data_dir().join("settings.json")
    }

    /// `data`.
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    /// `data\backup`.
    pub fn backup_dir(&self) -> PathBuf {
        self.data_dir().join("backup")
    }

    /// `data\backup\<yyyyMMdd-HHmmss>-<what>` that does not exist yet (`-2`,
    /// `-3`… when two backups happen in the same second). Not created.
    pub fn new_backup_dir(&self, what: &str) -> PathBuf {
        let ts = crate::platform::winapi::local_timestamp();
        let mut p = self.backup_dir().join(format!("{ts}-{what}"));
        let mut n = 2;
        while p.exists() {
            p = self.backup_dir().join(format!("{ts}-{what}-{n}"));
            n += 1;
        }
        p
    }

    /// `tmp`: temporary files of the Workbench and of the programs it runs.
    pub fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }

    /// `tmp\php`: the sessions, the uploads and the `sys_temp_dir` of PHP.
    pub fn php_tmp(&self) -> PathBuf {
        self.tmp_dir().join("php")
    }

    /// What the layout of before 2026-12-04 kept elsewhere, with the place it
    /// has now: the tool folders loose in `data`, and PHP and its log loose in
    /// `tmp`. `wb layout migrate` moves them (phase 16, part 2).
    pub fn old_locations(&self) -> Vec<(PathBuf, PathBuf)> {
        let data = self.data_dir();
        let tmp = self.tmp_dir();
        vec![
            (data.join("npm-cache"), self.npm_cache()),
            (data.join("pnpm-cache"), self.pnpm_cache()),
            (data.join("pnpm-state"), self.pnpm_state()),
            (data.join("uv-cache"), self.uv_cache()),
            (data.join("pip-cache"), self.pip_cache()),
            (data.join("python-user"), self.python_user_base()),
            (tmp.join("php_errors.log"), self.php_error_log()),
            (tmp.join("workbench-window.log"), self.window_log()),
        ]
    }

    /// `tmp\staging`: builds being extracted and checked before the move to
    /// `bin\php` (same volume, so the move is a rename).
    pub fn staging_dir(&self) -> PathBuf {
        self.tmp_dir().join("staging")
    }

    /// `data\downloads`: zips (`php\`, `pecl\`), the manifest and the catalog cache.
    pub fn downloads_dir(&self) -> PathBuf {
        self.data_dir().join("downloads")
    }

    /// `data\downloads\manifest.json`: SHA-256 of every downloaded file.
    pub fn manifest_path(&self) -> PathBuf {
        self.downloads_dir().join("manifest.json")
    }

    /// `data\downloads\catalog`: cached releases.json, archives listing and SPDX files.
    pub fn catalog_dir(&self) -> PathBuf {
        self.downloads_dir().join("catalog")
    }

    /// `etc\ssl\cacert.pem`: CAs for cURL and OpenSSL.
    pub fn cacert_path(&self) -> PathBuf {
        self.root.join(r"etc\ssl\cacert.pem")
    }

    /// `etc\ssl\cacert-workbench.pem`: `cacert.pem` plus the local CA, for
    /// PHP (`curl.cainfo`, `openssl.cafile`; phase 10).
    pub fn ca_bundle_path(&self) -> PathBuf {
        self.root.join(r"etc\ssl\cacert-workbench.pem")
    }

    /// `www`: each folder is a site `<folder>.test` (phase 9).
    pub fn www_dir(&self) -> PathBuf {
        self.root.join("www")
    }

    /// `etc\sites.json`: the definition of the sites (source of truth).
    pub fn sites_path(&self) -> PathBuf {
        self.root.join(r"etc\sites.json")
    }

    /// `etc\nginx`: the generated configuration of Nginx.
    pub fn nginx_conf_dir(&self) -> PathBuf {
        self.root.join(r"etc\nginx")
    }

    /// `tmp\nginx`: the prefix of Nginx (`-p`): `temp\`, `nginx.pid` and the
    /// configuration being tested (`next\`).
    /// `apps`: the projects that are not sites (front ends, mobile apps),
    /// made by "Novo projeto" since 02/12/2026.
    pub fn apps_dir(&self) -> PathBuf {
        self.root.join("apps")
    }

    /// `tmp\nginx\shares.json`: the shared sites of this run of the tray
    /// (phase 13).
    pub fn shares_file(&self) -> PathBuf {
        self.nginx_prefix().join("shares.json")
    }

    pub fn nginx_prefix(&self) -> PathBuf {
        self.tmp_dir().join("nginx")
    }

    /// `data\logs\nginx`: `error.log` and `access.log` of Nginx.
    pub fn nginx_logs(&self) -> PathBuf {
        self.logs_dir().join("nginx")
    }

    /// `etc\ssl\ca`: the certificate of the local CA of the Workbench.
    pub fn ssl_ca_dir(&self) -> PathBuf {
        self.root.join(r"etc\ssl\ca")
    }

    /// `etc\ssl\sites`: one `<site>.crt` and `<site>.key` per site.
    pub fn ssl_sites_dir(&self) -> PathBuf {
        self.root.join(r"etc\ssl\sites")
    }

    /// `data\cleanup`: the last analysis of the Cleanup (`last-scan.json`)
    /// and the result of the last cleaning (`last-run.json`).
    pub fn cleanup_dir(&self) -> PathBuf {
        self.data_dir().join("cleanup")
    }

    /// `etc\hosts.workbench`: the names the `hosts` block must have (read by
    /// `scripts\phase9\hosts-ADMIN.ps1`).
    pub fn hosts_list(&self) -> PathBuf {
        self.root.join(r"etc\hosts.workbench")
    }

    /// Expands the `{root}` and `{versionDir}` placeholders of the profile,
    /// with forward slashes (the style used in the generated php.ini files).
    pub fn expand(&self, template: &str, version_dir: &Path) -> String {
        template
            .replace("{root}", &forward(&self.root))
            .replace("{versionDir}", &forward(version_dir))
    }
}

fn forward(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_derive_from_root() {
        let l = Layout::new(r"D:\fake");
        assert_eq!(l.current_link(), PathBuf::from(r"D:\fake\bin\php\current"));
        assert_eq!(
            l.profile_path(),
            PathBuf::from(r"D:\fake\etc\php\profile.json")
        );
        assert_eq!(l.backup_dir(), PathBuf::from(r"D:\fake\data\backup"));
        assert_eq!(
            l.integration_entries(),
            [
                PathBuf::from(r"D:\fake\bin\php\current"),
                PathBuf::from(r"D:\fake\bin\composer"),
                PathBuf::from(r"D:\fake\data\composer\vendor\bin"),
                PathBuf::from(r"D:\fake\bin\wb"),
                PathBuf::from(r"D:\fake\bin\git\current\cmd"),
                PathBuf::from(r"D:\fake\bin\yarn"),
                PathBuf::from(r"D:\fake\bin\pnpm\current"),
                PathBuf::from(r"D:\fake\bin\node\current"),
                PathBuf::from(r"D:\fake\data\pnpm\bin"),
                PathBuf::from(r"D:\fake\data\yarn\bin"),
                PathBuf::from(r"D:\fake\bin\bun\current"),
                PathBuf::from(r"D:\fake\data\bun\bin"),
                PathBuf::from(r"D:\fake\bin\deno\current"),
                PathBuf::from(r"D:\fake\data\deno\bin"),
                PathBuf::from(r"D:\fake\bin\python\current"),
                PathBuf::from(r"D:\fake\bin\python\current\Scripts"),
                PathBuf::from(r"D:\fake\bin\uv\current"),
                PathBuf::from(r"D:\fake\data\uv\bin"),
                PathBuf::from(r"D:\fake\bin\java\current\bin"),
                PathBuf::from(r"D:\fake\bin\mysql\current\bin"),
                PathBuf::from(r"D:\fake\bin\postgresql\current\bin"),
                PathBuf::from(r"D:\fake\bin\sqlite\current"),
            ]
        );
        assert_eq!(l.webview_dir(), PathBuf::from(r"D:\fake\data\webview2"));
        assert_eq!(l.staging_dir(), PathBuf::from(r"D:\fake\tmp\staging"));
        assert_eq!(
            l.manifest_path(),
            PathBuf::from(r"D:\fake\data\downloads\manifest.json")
        );
        assert_eq!(
            l.catalog_dir(),
            PathBuf::from(r"D:\fake\data\downloads\catalog")
        );
        assert_eq!(
            l.cacert_path(),
            PathBuf::from(r"D:\fake\etc\ssl\cacert.pem")
        );
    }

    #[test]
    fn tool_folders_live_in_one_folder_per_tool() {
        let l = Layout::new(r"D:\fake");
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(l.npm_cache(), p(r"D:\fake\data\npm\cache"));
        assert_eq!(l.pnpm_cache(), p(r"D:\fake\data\pnpm\cache"));
        assert_eq!(l.pnpm_state(), p(r"D:\fake\data\pnpm\state"));
        assert_eq!(l.uv_cache(), p(r"D:\fake\data\uv\cache"));
        assert_eq!(l.pip_cache(), p(r"D:\fake\data\python\pip-cache"));
        assert_eq!(l.python_user_base(), p(r"D:\fake\data\python\user"));
        assert_eq!(l.php_tmp(), p(r"D:\fake\tmp\php"));
        assert_eq!(l.php_error_log(), p(r"D:\fake\data\logs\php_errors.log"));
        assert_eq!(l.window_log(), p(r"D:\fake\data\logs\workbench-window.log"));
        // Every old location is in data or tmp, and none is a new one.
        let new: Vec<PathBuf> = l.old_locations().into_iter().map(|(_, n)| n).collect();
        for (old, _) in l.old_locations() {
            assert!(old.starts_with(l.data_dir()) || old.starts_with(l.tmp_dir()));
            assert!(!new.contains(&old), "{}", old.display());
        }
    }

    #[test]
    fn expand_uses_forward_slashes() {
        let l = Layout::new(r"C:\workbench");
        let dir = l.php_dir().join("php-8.3.36-1-nts-Win32-vs16-x64");
        assert_eq!(
            l.expand("{versionDir}/ext", &dir),
            "C:/workbench/bin/php/php-8.3.36-1-nts-Win32-vs16-x64/ext"
        );
        assert_eq!(l.expand("{root}/tmp", &dir), "C:/workbench/tmp");
    }
}
