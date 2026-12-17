//! The caches of the Workbench: npm, pnpm (the store and its cache),
//! Composer, pip and uv (phase 14), the downloads and the WebView2 of the
//! window.

use std::path::{Path, PathBuf};

use super::walk::{self, is_link};
use super::{Category, Ctx, Item, Note, Removal, Target};
use crate::integration;
use crate::tools::packages;

fn contents(dir: &Path) -> Vec<PathBuf> {
    walk::children(dir).into_iter().map(|(p, _)| p).collect()
}

fn command(program: PathBuf, args: &[&str], env: Vec<(String, String)>) -> Removal {
    Removal::Command {
        program,
        args: args.iter().map(|s| s.to_string()).collect(),
        env,
    }
}

/// The environment of the Workbench for the package managers.
pub(crate) fn tool_env(ctx: &Ctx) -> Vec<(String, String)> {
    let l = ctx.layout;
    let mut env: Vec<(String, String)> = integration::env_vars(l)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
        .collect();
    // pnpm's and Composer's also without a version of ours installed: what is
    // pruned is always the folder of this root.
    for (name, value) in crate::tools::pnpm::env_vars(l) {
        if !env.iter().any(|(k, _)| k == name) {
            env.push((name.into(), value.to_string_lossy().into_owned()));
        }
    }
    env.push((
        "COMPOSER_HOME".into(),
        l.composer_home().to_string_lossy().into_owned(),
    ));
    env
}

pub(crate) fn scan(ctx: &Ctx, out: &mut Vec<Item>) {
    let l = ctx.layout;
    let env = tool_env(ctx);

    // npm: `npm cache clean --force` (removes `_cacache`).
    let npm = l.npm_cache();
    if npm.is_dir() && !contents(&npm).is_empty() {
        let node = l.node_current_link().join("node.exe");
        let cli = l
            .node_current_link()
            .join(r"node_modules\npm\bin\npm-cli.js");
        let removal = if node.is_file() && cli.is_file() {
            let mut e = env.clone();
            e.push((
                "npm_config_cache".into(),
                npm.to_string_lossy().into_owned(),
            ));
            Removal::Command {
                program: node,
                // The folder on the command line too: never another cache
                // (a global npmrc), whatever the configuration says.
                args: vec![
                    cli.to_string_lossy().into_owned(),
                    "cache".into(),
                    "clean".into(),
                    "--force".into(),
                    "--cache".into(),
                    npm.to_string_lossy().into_owned(),
                ],
                env: e,
            }
        } else {
            Removal::Permanent
        };
        let target = if matches!(removal, Removal::Command { .. }) {
            Target::Whole
        } else {
            Target::Entries {
                paths: vec![npm.join("_cacache")],
            }
        };
        let mut item = Item::new(
            Category::Npm,
            "npm-cache",
            &npm,
            "data\\npm\\cache".into(),
            target,
            removal,
        );
        item.measure_path = Some(npm.join("_cacache"));
        out.push(item);
    }

    // pnpm: `pnpm store prune` (the packages no project uses any more).
    let store = l.pnpm_home().join("store");
    let pnpm = l.pnpm_current_link().join("pnpm.exe");
    if store.is_dir() && pnpm.is_file() {
        let mut item = Item::new(
            Category::Pnpm,
            "pnpm-store",
            &store,
            "data\\pnpm\\store".into(),
            Target::Whole,
            // `--store-dir`: exactly this store, never the one of another
            // configuration.
            command(
                pnpm,
                &["store", "prune", "--store-dir", &store.to_string_lossy()],
                env.clone(),
            ),
        );
        item.links = true;
        // What the prune can free: the package files with no other link.
        // Not `index.db` (the index, never pruned). Still an upper bound:
        // pnpm 12 keeps the files the lockfiles of the projects it knows
        // refer to, even when no `node_modules` links them (seen on the PC
        // in phase 11: 22 MB kept of 58 estimated).
        item.measure_path = walk::children(&store)
            .into_iter()
            .map(|(p, _)| p.join("files"))
            .find(|p| p.is_dir());
        out.push(item);
    }
    let cache = l.pnpm_cache();
    if cache.is_dir() {
        let entries = contents(&cache);
        if !entries.is_empty() {
            let mut item = Item::new(
                Category::Pnpm,
                "pnpm-cache",
                &cache,
                "data\\pnpm\\cache".into(),
                Target::Entries { paths: entries },
                Removal::Permanent,
            );
            item.links = true;
            out.push(item);
        }
    }

    // Composer: `composer clear-cache`.
    let ccache = l.composer_home().join("cache");
    if ccache.is_dir() && !contents(&ccache).is_empty() {
        let php = l.current_link().join("php.exe");
        // The active version, or the loose phar of before phase 18.
        let phar = crate::tools::composer::phar(l).unwrap_or_default();
        let (target, removal) = if php.is_file() && phar.is_file() {
            let mut e = env.clone();
            e.push((
                "COMPOSER_CACHE_DIR".into(),
                ccache.to_string_lossy().into_owned(),
            ));
            (
                Target::Whole,
                Removal::Command {
                    program: php,
                    args: vec![
                        phar.to_string_lossy().into_owned(),
                        "clear-cache".into(),
                        "--no-interaction".into(),
                    ],
                    env: e,
                },
            )
        } else {
            (
                Target::Entries {
                    paths: contents(&ccache),
                },
                Removal::Permanent,
            )
        };
        out.push(Item::new(
            Category::Composer,
            "composer-cache",
            &ccache,
            "data\\composer\\cache".into(),
            target,
            removal,
        ));
    }

    python(ctx, &env, out);
    yarn(ctx, out);
    runtimes(ctx, out);
    downloads(ctx, out);
    webview(ctx, out);
}

/// pip: `python -m pip cache purge --cache-dir`; uv: `uv cache clean
/// --cache-dir`. Each gets the exact folder on its command line; without
/// the program, the contents go for good.
fn python(ctx: &Ctx, env: &[(String, String)], out: &mut Vec<Item>) {
    let l = ctx.layout;
    let pip = l.pip_cache();
    if pip.is_dir() && !contents(&pip).is_empty() {
        let py = l.python_current_link().join("python.exe");
        let (target, removal) = if py.is_file() {
            (
                Target::Whole,
                command(
                    py,
                    &[
                        "-I",
                        "-m",
                        "pip",
                        "cache",
                        "purge",
                        "--cache-dir",
                        &pip.to_string_lossy(),
                    ],
                    env.to_vec(),
                ),
            )
        } else {
            (
                Target::Entries {
                    paths: contents(&pip),
                },
                Removal::Permanent,
            )
        };
        out.push(Item::new(
            Category::Python,
            "pip-cache",
            &pip,
            "data\\python\\pip-cache".into(),
            target,
            removal,
        ));
    }
    let uvc = l.uv_cache();
    if uvc.is_dir() && !contents(&uvc).is_empty() {
        let uv = l.uv_current_link().join("uv.exe");
        let (target, removal) = if uv.is_file() {
            (
                Target::Whole,
                command(
                    uv,
                    &["cache", "clean", "--cache-dir", &uvc.to_string_lossy()],
                    env.to_vec(),
                ),
            )
        } else {
            (
                Target::Entries {
                    paths: contents(&uvc),
                },
                Removal::Permanent,
            )
        };
        let mut item = Item::new(
            Category::Python,
            "uv-cache",
            &uvc,
            "data\\uv\\cache".into(),
            target,
            removal,
        );
        // uv links the files of its cache into the venvs.
        item.links = true;
        out.push(item);
    }
}

/// Yarn (phase 19): the cache of Yarn 1 and the global cache of Yarn 2+,
/// their contents for good (both are filled again by the next install).
/// The cache of a project (`.yarn\cache`, the zero-install) is never here.
fn yarn(ctx: &Ctx, out: &mut Vec<Item>) {
    let l = ctx.layout;
    for (id, dir, label) in [
        ("yarn-cache", l.yarn_cache(), "data\\yarn\\cache"),
        (
            "yarn-berry-cache",
            l.yarn_berry().join("cache"),
            "data\\yarn\\berry\\cache",
        ),
    ] {
        let entries = contents(&dir);
        if dir.is_dir() && !entries.is_empty() {
            out.push(Item::new(
                Category::Yarn,
                id,
                &dir,
                label.into(),
                Target::Entries { paths: entries },
                Removal::Permanent,
            ));
        }
    }
}

/// Bun and Deno (phase 19): their caches, for good (the next install or run
/// fills them again). The programs they install (data/bun/bin,
/// data/deno/bin) and Bun's global packages are not here.
fn runtimes(ctx: &Ctx, out: &mut Vec<Item>) {
    let l = ctx.layout;
    for (cat, id, dir, label) in [
        (
            Category::Bun,
            "bun-cache",
            l.bun_cache(),
            "data\\bun\\install\\cache",
        ),
        (
            Category::Deno,
            "deno-cache",
            l.deno_cache(),
            "data\\deno\\cache",
        ),
    ] {
        let entries = contents(&dir);
        if dir.is_dir() && !entries.is_empty() {
            out.push(Item::new(
                cat,
                id,
                &dir,
                label.into(),
                Target::Entries { paths: entries },
                Removal::Permanent,
            ));
        }
    }
}

/// Whose a downloaded program is, for the cleanup.
enum Download {
    /// Of a version that is not installed.
    Old,
    /// Of an installed version.
    Installed,
    /// Read again by a later install or update (PECL, PostGIS, WordPress),
    /// and what Workbench does not recognise.
    Reused,
}

/// `top` is the folder of `data\downloads` the file is under.
fn classify(ctx: &Ctx, top: &str, path: &Path, file: &str) -> Download {
    let l = ctx.layout;
    if let Some((key, name)) = packages::owner(l, path) {
        let dir = l.root.join("bin").join(key).join(name);
        return match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() && !is_link(&m) => Download::Installed,
            _ => Download::Old,
        };
    }
    if top != "pecl" {
        return Download::Reused;
    }
    // php_<ext>-<ver>-<x.y>-nts-…: of use while there is a PHP of that line.
    let stem = file.strip_suffix(".zip").unwrap_or(file);
    let Some(line) = stem.split('-').nth(2) else {
        return Download::Reused;
    };
    let prefix = format!("php-{line}.");
    let any = walk::children(&l.php_dir()).iter().any(|(p, m)| {
        m.is_dir()
            && !is_link(m)
            && p.file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(&prefix))
    });
    if any { Download::Reused } else { Download::Old }
}

fn downloads(ctx: &Ctx, out: &mut Vec<Item>) {
    let dir = ctx.layout.downloads_dir();
    if !dir.is_dir() {
        return;
    }
    let (mut old, mut done, mut reused) = (Vec::new(), Vec::new(), Vec::new());
    let (mut partial, mut bad) = (Vec::new(), Vec::new());
    let mut stack = vec![dir.clone()];
    while let Some(d) = stack.pop() {
        for (p, m) in walk::children(&d) {
            if is_link(&m) {
                continue;
            }
            let rel = p.strip_prefix(&dir).unwrap_or(&p).to_path_buf();
            let top = rel
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if m.is_dir() {
                if top != "catalog" {
                    stack.push(p);
                }
                continue;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let lower = name.to_lowercase();
            if d == dir && (lower == "manifest.json" || lower.starts_with("manifest.json")) {
                continue;
            }
            if lower.ends_with(".part") || lower.ends_with(".part.json") {
                // A download in progress holds its `.part` open.
                if !crate::platform::winapi::in_use(&p) {
                    partial.push(p);
                }
            } else if lower.contains(".bad-") {
                bad.push(p);
            } else if packages::is_package_file(&lower) {
                match classify(ctx, &top, &p, &name) {
                    Download::Old => old.push(p),
                    Download::Installed => done.push(p),
                    Download::Reused => reused.push(p),
                }
            }
        }
    }
    let busy = ctx.opts.downloads_busy;
    for (kind, paths, marked) in [
        ("downloads-old", old, true),
        ("downloads-installed", done, true),
        ("downloads-reused", reused, false),
        ("downloads-partial", partial, true),
        ("downloads-bad", bad, true),
    ] {
        if paths.is_empty() {
            continue;
        }
        let mut item = Item::new(
            Category::Downloads,
            kind,
            &dir,
            format!("data\\downloads ({kind})"),
            Target::Entries { paths },
            Removal::Permanent,
        );
        item.marked = marked;
        if kind == "downloads-installed" {
            item.note = Some(Note::new("installed", ""));
        }
        if kind == "downloads-reused" {
            item.note = Some(Note::new("reused", ""));
        }
        if busy && kind == "downloads-partial" {
            item.block("downloads-busy", "");
        }
        out.push(item);
    }
    let catalog = ctx.layout.catalog_dir();
    let entries = contents(&catalog);
    if !entries.is_empty() {
        out.push(Item::new(
            Category::Downloads,
            "catalog",
            &catalog,
            "data\\downloads\\catalog".into(),
            Target::Entries { paths: entries },
            Removal::Permanent,
        ));
    }
}

/// The caches of WebView2 that it makes again; its settings and the rest
/// stay. Only with the window closed.
const WEBVIEW_CACHES: &[&str] = &[
    r"EBWebView\Default\Cache",
    r"EBWebView\Default\Code Cache",
    r"EBWebView\Default\GPUCache",
    r"EBWebView\Default\DawnGraphiteCache",
    r"EBWebView\Default\DawnWebGPUCache",
    r"EBWebView\GrShaderCache",
    r"EBWebView\GraphiteDawnCache",
    r"EBWebView\ShaderCache",
];

/// True while a WebView2 uses `data\webview2` (its lock file is held).
pub fn webview_open(layout: &crate::Layout) -> bool {
    let lock = layout.webview_dir().join(r"EBWebView\lockfile");
    lock.is_file() && crate::platform::winapi::in_use(&lock)
}

fn webview(ctx: &Ctx, out: &mut Vec<Item>) {
    let dir = ctx.layout.webview_dir();
    let paths: Vec<PathBuf> = WEBVIEW_CACHES
        .iter()
        .map(|r| dir.join(r))
        .filter(|p| p.is_dir())
        .collect();
    if paths.is_empty() {
        return;
    }
    let mut item = Item::new(
        Category::Webview,
        "webview-cache",
        &dir,
        "data\\webview2".into(),
        Target::Entries { paths },
        Removal::Permanent,
    );
    let open = ctx
        .opts
        .window_open
        .unwrap_or_else(|| webview_open(ctx.layout));
    if open {
        item.block("window-open", "");
    }
    out.push(item);
}
