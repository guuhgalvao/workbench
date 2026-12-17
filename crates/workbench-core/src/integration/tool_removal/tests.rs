use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::*;
use crate::install::download::FolderTrash;
use crate::platform::env::ValueKind;
use crate::platform::junction::LinkState;
use crate::testing::{self, TestDir, TestKey};
use crate::tools::{plan_remove, use_version};

struct World {
    t: TestDir,
    l: Layout,
    k: TestKey,
    trash: FolderTrash,
}

fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = t.layout();
    let k = TestKey::new(tag);
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    World { t, l, k, trash }
}

impl World {
    fn set(&self, name: &str, value: &Path) {
        self.k
            .set_user_value(name, &value.to_string_lossy(), ValueKind::Sz);
    }

    fn var(&self, name: &str) -> Option<String> {
        env::read(&self.k.user(), name).unwrap().map(|v| v.raw)
    }

    fn remove(&self, tool: Tool, query: &str) -> Leftovers {
        let plan = plan_remove(&self.l, tool, query).unwrap();
        remove_version(&self.l, tool, &plan, &self.k.user(), &self.trash).unwrap()
    }

    /// An installed version, active.
    fn active(&self, tool: Tool, dir: PathBuf) -> PathBuf {
        use_version(&self.l, tool, &dir.file_name().unwrap().to_string_lossy()).unwrap();
        dir
    }
}

fn composer_install(l: &Layout) -> PathBuf {
    let dir = l.composer_dir().join("composer-2.11.0");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("composer.phar"), "composer 2.11.0 (fake)").unwrap();
    dir
}

#[test]
fn the_only_version_of_an_optional_tool_goes_with_current() {
    let w = world("rm-only");
    let tools = [
        (Tool::Node, testing::fake_node_install(&w.l, "24.1.0", &[])),
        (Tool::Pnpm, testing::fake_pnpm_install(&w.l, "12.0.0")),
        (Tool::Bun, testing::fake_bun_install(&w.l, "1.3.0")),
        (Tool::Deno, testing::fake_deno_install(&w.l, "2.5.0")),
        (Tool::Java, testing::fake_java_install(&w.l, "25.0.5.1")),
        (Tool::Mailpit, testing::fake_mailpit_install(&w.l, "1.30.0")),
        (Tool::Composer, composer_install(&w.l)),
    ];
    for (tool, dir) in tools {
        let dir = w.active(tool, dir);
        let version = tool
            .parse_folder(&dir.file_name().unwrap().to_string_lossy())
            .unwrap();
        w.remove(tool, &version.to_string());
        assert!(!dir.exists(), "{tool:?}");
        assert_eq!(
            junction::read(&tool.current_link(&w.l)).unwrap(),
            LinkState::Missing,
            "{tool:?}"
        );
    }
}

#[test]
fn the_variables_of_the_workbench_go_with_the_last_version() {
    let w = world("rm-vars");
    let bun = w.active(Tool::Bun, testing::fake_bun_install(&w.l, "1.3.0"));
    testing::fake_deno_install(&w.l, "2.5.0");
    for (name, value) in crate::tools::bun::env_vars(&w.l)
        .into_iter()
        .chain(crate::tools::deno::env_vars(&w.l))
    {
        w.set(name, &value);
    }
    // A value of someone else stays.
    w.k.set_user_value("BUN_INSTALL", r"C:\my\bun", ValueKind::Sz);
    let left = w.remove(Tool::Bun, "1.3.0");
    assert!(!bun.exists());
    assert!(left.vars.is_empty(), "{left:?}");
    assert_eq!(w.var("BUN_INSTALL").as_deref(), Some(r"C:\my\bun"));

    w.active(Tool::Deno, w.l.root.join(r"bin\deno\deno-2.5.0-win-x64"));
    let left = w.remove(Tool::Deno, "2.5.0");
    assert_eq!(
        left.vars,
        ["DENO_DIR", "DENO_INSTALL_ROOT", "DENO_NO_UPDATE_CHECK"]
    );
    for name in &left.vars {
        assert_eq!(w.var(name), None, "{name}");
    }
    assert_eq!(fs::read_dir(w.l.backup_dir()).unwrap().count(), 1);
}

#[test]
fn composer_and_yarn_take_their_launchers_and_the_composer_home() {
    let w = world("rm-launchers");
    let composer = w.active(Tool::Composer, composer_install(&w.l));
    let yarn = w.active(Tool::Yarn, testing::fake_yarn_install(&w.l, "4.19.0"));
    w.set(COMPOSER_HOME, &w.l.composer_home());
    assert!(composer.exists() && yarn.exists());
    let launcher = w.l.composer_dir().join("composer.bat");
    assert!(launcher.is_file());

    let left = w.remove(Tool::Composer, "2.11.0");
    assert_eq!(left.vars, [COMPOSER_HOME]);
    assert_eq!(left.launchers.len(), 2);
    assert!(!launcher.exists());
    assert_eq!(w.var(COMPOSER_HOME), None);

    let left = w.remove(Tool::Yarn, "4.19.0");
    assert_eq!(left.launchers.len(), 3);
    assert!(left.launchers.iter().all(|p| !p.exists()));
}

#[test]
fn another_version_keeps_current_the_variables_and_the_launchers() {
    let w = world("rm-two");
    testing::fake_java_install(&w.l, "17.0.21.1");
    let new = testing::fake_java_install(&w.l, "25.0.5.1");
    w.active(Tool::Java, new);
    w.set("JAVA_HOME", &w.l.java_current_link());
    assert!(matches!(
        plan_remove(&w.l, Tool::Java, "25"),
        Err(Error::ActiveTool { .. })
    ));
    let left = w.remove(Tool::Java, "17");
    assert_eq!(left, Leftovers::default());
    assert!(w.var("JAVA_HOME").is_some());
}

#[test]
fn the_core_of_the_sites_and_databases_leaves_and_the_data_stays() {
    let w = world("rm-core");
    let kept = [
        r"data\mysql\8.4\ibdata1",
        r"data\postgresql\18\PG_VERSION",
        r"etc\mysql\my.ini",
        r"etc\sites.json",
        r"etc\nginx\nginx.conf",
    ]
    .map(|p| w.l.root.join(p));
    for p in &kept {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x").unwrap();
    }
    for (tool, old, dir, v) in [
        (
            Tool::Nginx,
            testing::fake_nginx_install(&w.l, "1.28.0"),
            testing::fake_nginx_install(&w.l, "1.30.1"),
            "1.30.1",
        ),
        (
            Tool::Mysql,
            testing::fake_mysql_install(&w.l, "8.4.8"),
            testing::fake_mysql_install(&w.l, "8.4.9"),
            "8.4.9",
        ),
        (
            Tool::Postgres,
            testing::fake_postgres_install(&w.l, "18.6"),
            testing::fake_postgres_install(&w.l, "18.7"),
            "18.7",
        ),
    ] {
        w.active(tool, dir.clone());
        // With another version to switch to, the active one stays.
        assert!(
            matches!(plan_remove(&w.l, tool, v), Err(Error::ActiveTool { .. })),
            "{tool:?}"
        );
        std::fs::remove_dir_all(&old).unwrap();
        w.remove(tool, v);
        assert!(!dir.exists(), "{tool:?}");
        assert!(
            !junction::is_reparse_point(&tool.current_link(&w.l)),
            "{tool:?}"
        );
    }
    for p in &kept {
        assert!(p.is_file(), "{}", p.display());
    }
}

#[test]
fn the_default_manager_goes_back_to_automatic() {
    let w = world("rm-manager");
    w.active(Tool::Pnpm, testing::fake_pnpm_install(&w.l, "12.0.0"));
    manager::set_default(&w.l, Some(PackageManager::Pnpm)).unwrap();
    let left = w.remove(Tool::Pnpm, "12.0.0");
    assert!(left.default_manager);
    assert_eq!(manager::chosen_default(&w.l), None);
}

#[test]
fn a_python_line_without_versions_loses_its_junction() {
    let w = world("rm-python");
    testing::fake_python_install(&w.l, "3.12.9");
    let new = testing::fake_python_install(&w.l, "3.13.2");
    w.active(Tool::Python, new);
    let (old_line, new_line) = (w.l.python_dir().join("3.12"), w.l.python_dir().join("3.13"));
    assert!(junction::is_reparse_point(&old_line));

    let left = w.remove(Tool::Python, "3.12.9");
    assert_eq!(left.line_links, std::slice::from_ref(&old_line));
    assert!(fs::symlink_metadata(&old_line).is_err());
    assert!(junction::is_reparse_point(&new_line));

    w.remove(Tool::Python, "3.13.2");
    assert!(fs::symlink_metadata(&new_line).is_err());
}

#[test]
fn node_warns_about_the_yarn_that_runs_on_it() {
    let w = world("rm-node");
    w.active(Tool::Node, testing::fake_node_install(&w.l, "24.1.0", &[]));
    testing::fake_yarn_install(&w.l, "1.22.22");
    let plan = plan_remove(&w.l, Tool::Node, "24.1.0").unwrap();
    let left = plan_leftovers(&w.l, Tool::Node, &plan, &w.k.user()).unwrap();
    assert_eq!(left.needed_by, [Tool::Yarn]);
}

/// A Recycle Bin that refuses (a folder in use).
struct Refusing;

impl Trash for Refusing {
    fn trash(&self, path: &Path) -> Result<()> {
        Err(Error::Trash {
            path: path.to_path_buf(),
            message: "in use".into(),
        })
    }
}

#[test]
fn current_comes_back_when_the_recycle_bin_refuses() {
    let w = world("rm-refused");
    let dir = w.active(Tool::Deno, testing::fake_deno_install(&w.l, "2.5.0"));
    w.set("DENO_DIR", &w.l.root.join(r"data\deno\cache"));
    let plan = plan_remove(&w.l, Tool::Deno, "2.5.0").unwrap();
    assert!(remove_version(&w.l, Tool::Deno, &plan, &w.k.user(), &Refusing).is_err());
    assert_eq!(
        junction::read(&Tool::Deno.current_link(&w.l)).unwrap(),
        LinkState::Junction(dir)
    );
    assert!(w.var("DENO_DIR").is_some());
}

#[test]
fn a_running_mailpit_or_cloudflared_is_not_removed() {
    let w = world("rm-running");
    let comspec = std::env::var("ComSpec").unwrap();
    let cloudflared =
        w.l.root
            .join(r"bin\cloudflared\cloudflared-2026.11.0-win-x64");
    fs::create_dir_all(&cloudflared).unwrap();
    for (tool, dir, exe, v) in [
        (
            Tool::Mailpit,
            testing::fake_mailpit_install(&w.l, "1.30.0"),
            "mailpit.exe",
            "1.30.0",
        ),
        (
            Tool::Cloudflared,
            cloudflared,
            "cloudflared.exe",
            "2026.11.0",
        ),
    ] {
        // A program that waits on its input, under the name of the tool.
        fs::copy(&comspec, dir.join(exe)).unwrap();
        w.active(tool, dir.clone());
        let mut child = Command::new(dir.join(exe))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let refused = plan_remove(&w.l, tool, v);
        let _ = child.kill();
        let _ = child.wait();
        match refused {
            Err(Error::InUse { pids, .. }) => {
                assert!(pids.contains(&child.id().to_string()), "{pids}")
            }
            other => panic!("{tool:?}: {:?}", other.map(|p| p.name)),
        }
    }
    let _ = &w.t;
}
