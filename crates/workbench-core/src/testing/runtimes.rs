//! Fakes for Bun and Deno (phase 19): their GitHub releases and the folders
//! an install leaves.

use std::fs;
use std::path::{Path, PathBuf};

use super::write_zip;
use crate::layout::Layout;

/// A fake GitHub for Bun: `repos\oven-sh\bun\releases` and the zips (the
/// normal build and the baseline one), each with its folder like the real zip.
pub fn fake_bun_releases(dir: &Path, versions: &[&str]) {
    let mut rel = Vec::new();
    for v in versions {
        let mut assets = Vec::new();
        for (asset, top) in [
            (crate::tools::bun::ASSET, "bun-windows-x64"),
            (
                crate::tools::bun::ASSET_BASELINE,
                "bun-windows-x64-baseline",
            ),
        ] {
            let zip = dir.join(format!(r"oven-sh\bun\releases\download\bun-v{v}\{asset}"));
            write_zip(
                &zip,
                &[(format!("{top}/bun.exe"), format!("bun {v}").into_bytes())],
            );
            let sha = crate::install::download::sha256_file(&zip).expect("sha");
            assets.push(serde_json::json!({
                "name": asset,
                "browser_download_url": format!("https://github.com/oven-sh/bun/releases/download/bun-v{v}/{asset}"),
                "size": fs::metadata(&zip).expect("zip").len(),
                "digest": format!("sha256:{sha}")
            }));
        }
        rel.push(serde_json::json!({
            "tag_name": format!("bun-v{v}"),
            "prerelease": false,
            "published_at": "2026-12-02T10:00:00Z",
            "assets": assets
        }));
    }
    let api = dir.join(r"repos\oven-sh\bun\releases");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&rel).expect("json")).expect("releases");
}

/// A fake GitHub for Deno: `repos\denoland\deno\releases` and the zips.
pub fn fake_deno_releases(dir: &Path, versions: &[&str]) {
    let mut rel = Vec::new();
    for v in versions {
        let asset = crate::tools::deno::ASSET;
        let zip = dir.join(format!(r"denoland\deno\releases\download\v{v}\{asset}"));
        write_zip(
            &zip,
            &[("deno.exe".to_string(), format!("deno {v}").into_bytes())],
        );
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        rel.push(serde_json::json!({
            "tag_name": format!("v{v}"),
            "prerelease": false,
            "published_at": "2026-12-03T10:00:00Z",
            "assets": [{
                "name": asset,
                "browser_download_url": format!("https://github.com/denoland/deno/releases/download/v{v}/{asset}"),
                "size": fs::metadata(&zip).expect("zip").len(),
                "digest": format!("sha256:{sha}")
            }]
        }));
    }
    let api = dir.join(r"repos\denoland\deno\releases");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&rel).expect("json")).expect("releases");
}

/// A fake installed Bun (`bin\bun\bun-<v>-win-x64`), sealed as an install
/// leaves it.
pub fn fake_bun_install(layout: &Layout, v: &str) -> PathBuf {
    let dir = layout.bun_dir().join(format!("bun-{v}-win-x64"));
    fs::create_dir_all(&dir).expect("bun dir");
    fs::write(dir.join("bun.exe"), format!("bun {v}")).expect("bun.exe");
    fs::write(dir.join("bunx.exe"), format!("bun {v}")).expect("bunx.exe");
    crate::tools::seal::write(&dir, "bun.exe").expect("seal");
    dir
}

/// A fake installed Deno (`bin\deno\deno-<v>-win-x64`), sealed.
pub fn fake_deno_install(layout: &Layout, v: &str) -> PathBuf {
    let dir = layout.deno_dir().join(format!("deno-{v}-win-x64"));
    fs::create_dir_all(&dir).expect("deno dir");
    fs::write(dir.join("deno.exe"), format!("deno {v}")).expect("deno.exe");
    crate::tools::seal::write(&dir, "deno.exe").expect("seal");
    dir
}

/// A fake installed managed CLI (`bin\<id>\<id>-<v>-win-x64`, phase 25),
/// with the `current` junction and the seal, as an install leaves it.
/// Returns the folder of the executable.
pub fn fake_cli_install(layout: &Layout, id: &str, v: &str) -> PathBuf {
    let cli = crate::clis::find(id).expect("a managed CLI");
    let m = cli.managed.as_ref().expect("managed");
    let dir = crate::clis::install::bin_dir(layout, id).join(format!("{id}-{v}-win-x64"));
    let at = match &m.inner {
        Some(inner) => dir.join(inner),
        None => dir.clone(),
    };
    fs::create_dir_all(&at).expect("cli dir");
    fs::write(at.join(&m.exe), format!("{id} {v}")).expect("cli exe");
    if m.seal {
        crate::tools::seal::write(&at, &m.exe).expect("seal");
    }
    crate::install::current::switch(&crate::clis::install::current_link(layout, id), &dir)
        .expect("current");
    at
}
