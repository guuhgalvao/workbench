//! Fake Node and pnpm releases (a local "server" folder for
//! [`crate::install::download::DirFetcher`]) and a fake `node.exe` / `pnpm.exe`.
//!
//! The fake executables are text files: `node <x.y.z>` or `pnpm <x.y.z>`.
//! [`FakeTool`] answers `node -v`, `npm -v`, `npm config get cache` and
//! `pnpm -v` from them and from the files around them, as the real ones would.

use std::fs;
use std::path::Path;

use super::write_zip;
use crate::error::Result;
use crate::platform::exec::Output;
use crate::platform::exec::Runner;
use crate::util::semver::Version;

/// The fake Node release of `v` (`node-v<v>-win-x64.zip`, with its top
/// folder) as zip entries.
pub fn node_zip_entries(v: &str, npm: &str) -> Vec<(String, Vec<u8>)> {
    let top = format!("node-v{v}-win-x64");
    vec![
        (format!("{top}/node.exe"), format!("node {v}").into_bytes()),
        (format!("{top}/npm.cmd"), b"@echo npm".to_vec()),
        (
            format!("{top}/node_modules/npm/package.json"),
            format!("{{\"name\":\"npm\",\"version\":\"{npm}\"}}").into_bytes(),
        ),
        (
            format!("{top}/node_modules/npm/bin/npm-cli.js"),
            b"// npm".to_vec(),
        ),
        (
            format!("{top}/node_modules/corepack/package.json"),
            b"{}".to_vec(),
        ),
    ]
}

/// A fake `nodejs.org/dist`: `dist\index.json`, and for each `(version,
/// lts codename or "")`, `dist\v<x>\node-v<x>-win-x64.zip` and its
/// `SHASUMS256.txt`.
pub fn fake_node_dist(dir: &Path, versions: &[(&str, &str)]) {
    let dist = dir.join("dist");
    fs::create_dir_all(&dist).expect("dist");
    let mut index = Vec::new();
    for (v, lts) in versions {
        let vdir = dist.join(format!("v{v}"));
        let file = format!("node-v{v}-win-x64.zip");
        let zip = vdir.join(&file);
        write_zip(&zip, &node_zip_entries(v, "11.13.0"));
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        fs::write(
            vdir.join("SHASUMS256.txt"),
            format!(
                "{}  node-v{v}-darwin-x64.tar.gz\n{sha}  {file}\n",
                "0".repeat(64)
            ),
        )
        .expect("shasums");
        index.push(serde_json::json!({
            "version": format!("v{v}"),
            "date": "2026-11-10",
            "files": ["win-x64-zip", "win-x64-msi"],
            "npm": "11.13.0",
            "lts": if lts.is_empty() { serde_json::Value::Bool(false) } else { serde_json::Value::String(lts.to_string()) },
            "security": false
        }));
    }
    fs::write(
        dist.join("index.json"),
        serde_json::to_string(&index).expect("json"),
    )
    .expect("index.json");
}

/// A fake GitHub: `repos\pnpm\pnpm\releases` (the API answer) and
/// `pnpm\pnpm\releases\download\v<x>\pnpm-win32-x64.zip` for each version.
pub fn fake_pnpm_releases(dir: &Path, versions: &[&str]) {
    let mut rel = Vec::new();
    for v in versions {
        let zip = dir.join(format!(
            r"pnpm\pnpm\releases\download\v{v}\pnpm-win32-x64.zip"
        ));
        write_zip(
            &zip,
            &[
                ("pnpm.exe".to_string(), format!("pnpm {v}").into_bytes()),
                ("LICENSE".to_string(), b"MIT".to_vec()),
            ],
        );
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        rel.push(serde_json::json!({
            "tag_name": format!("v{v}"),
            "prerelease": false,
            "published_at": "2026-11-17T20:20:31Z",
            "assets": [{
                "name": "pnpm-win32-x64.zip",
                "browser_download_url": format!("https://github.com/pnpm/pnpm/releases/download/v{v}/pnpm-win32-x64.zip"),
                "size": fs::metadata(&zip).expect("zip").len(),
                "digest": format!("sha256:{sha}")
            }]
        }));
    }
    let api = dir.join(r"repos\pnpm\pnpm\releases");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&rel).expect("json")).expect("releases");
}

/// A fake npm registry for Yarn (phase 19): the metadata of `yarn` and of
/// `@yarnpkg/cli-dist` (`<dir>\yarn\index.json`, `<dir>\@yarnpkg\cli-dist\index.json`)
/// and the tarballs (`yarn\-\yarn-<v>.tgz`, `@yarnpkg\cli-dist\-\cli-dist-<v>.tgz`),
/// each with `package\bin\yarn.js` and `package\package.json`, and its
/// SHA-512 `integrity`. The `yarn` package also carries its `berry` tag
/// (2.4.3), which the catalog leaves out.
pub fn fake_yarn_registry(dir: &Path, versions: &[&str]) {
    use sha2::Digest as _;
    let mut classic = serde_json::Map::new();
    let mut berry = serde_json::Map::new();
    let mut classic_time = serde_json::Map::new();
    let mut berry_time = serde_json::Map::new();
    for v in versions {
        let ver = Version::parse(v).expect("version");
        let (folder, file, url) = if ver.major == 1 {
            (
                dir.join(r"yarn\-"),
                format!("yarn-{v}.tgz"),
                format!("https://registry.npmjs.org/yarn/-/yarn-{v}.tgz"),
            )
        } else {
            (
                dir.join(r"@yarnpkg\cli-dist\-"),
                format!("cli-dist-{v}.tgz"),
                format!("https://registry.npmjs.org/@yarnpkg/cli-dist/-/cli-dist-{v}.tgz"),
            )
        };
        let tgz = folder.join(&file);
        write_tar_gz(
            &tgz,
            &[
                (
                    "package/bin/yarn.js".to_string(),
                    format!("// yarn {v}").into_bytes(),
                ),
                (
                    "package/package.json".to_string(),
                    format!(r#"{{"name":"yarn","version":"{v}"}}"#).into_bytes(),
                ),
            ],
        );
        let data = fs::read(&tgz).expect("tgz");
        let integrity = format!(
            "sha512-{}",
            crate::util::base64(&sha2::Sha512::digest(&data))
        );
        let entry = serde_json::json!({
            "version": v,
            "dist": {"tarball": url, "integrity": integrity}
        });
        if ver.major == 1 {
            classic.insert(v.to_string(), entry);
            classic_time.insert(v.to_string(), "2024-03-09T21:42:20.123Z".into());
        } else {
            berry.insert(v.to_string(), entry);
            berry_time.insert(v.to_string(), "2026-11-21T17:35:27.000Z".into());
        }
    }
    classic.insert(
        "2.4.3".into(),
        serde_json::json!({"version": "2.4.3", "dist": {
            "tarball": "https://registry.npmjs.org/yarn/-/yarn-2.4.3.tgz",
            "integrity": "sha512-AAAA"}}),
    );
    for (sub, versions, time) in [
        (r"yarn", classic, classic_time),
        (r"@yarnpkg\cli-dist", berry, berry_time),
    ] {
        let d = dir.join(sub);
        fs::create_dir_all(&d).expect("registry dir");
        fs::write(
            d.join("index.json"),
            serde_json::to_string(&serde_json::json!({"versions": versions, "time": time}))
                .expect("json"),
        )
        .expect("index.json");
    }
}

/// A fake installed Yarn version (`bin\yarn\yarn-<v>\bin\yarn.js`).
pub fn fake_yarn_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout.yarn_dir().join(format!("yarn-{v}"));
    fs::create_dir_all(dir.join("bin")).expect("yarn dir");
    fs::write(dir.join(r"bin\yarn.js"), format!("// yarn {v}")).expect("yarn.js");
    fs::write(
        dir.join("package.json"),
        format!(r#"{{"name":"yarn","version":"{v}"}}"#),
    )
    .expect("package.json");
    dir
}

/// Writes a `.tar.gz` with `entries` (name, data).
pub fn write_tar_gz(path: &Path, entries: &[(String, Vec<u8>)]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    let f = fs::File::create(path).expect("tar.gz");
    let gz = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
    let mut b = tar::Builder::new(gz);
    for (name, data) in entries {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, name, &data[..]).expect("entry");
    }
    b.into_inner().expect("tar").finish().expect("gz");
}

/// The entries of a fake python-build-standalone archive of `v` (with its
/// `python/` top folder).
pub fn python_entries(v: &str) -> Vec<(String, Vec<u8>)> {
    let ver = Version::parse(v).expect("version");
    vec![
        (
            "python/python.exe".into(),
            format!("python {v}").into_bytes(),
        ),
        (
            "python/pythonw.exe".into(),
            format!("python {v}").into_bytes(),
        ),
        (
            format!("python/python{}{}.dll", ver.major, ver.minor),
            b"dll".to_vec(),
        ),
        ("python/Lib/os.py".into(), b"# os".to_vec()),
        (
            "python/Lib/site-packages/pip/__init__.py".into(),
            b"__version__ = '25.0.1'".to_vec(),
        ),
        (
            "python/Lib/site-packages/pip-25.0.1.dist-info/METADATA".into(),
            b"Name: pip".to_vec(),
        ),
        ("python/Scripts/.empty".into(), Vec::new()),
    ]
}

/// A fake GitHub for python-build-standalone: the tags (`tags` listed, the
/// newest first) and, for the release `tag`, the archives of `versions` and
/// the `SHA256SUMS`. A tag without a release has no `SHA256SUMS`.
pub fn fake_python_releases(dir: &Path, tags: &[&str], tag: &str, versions: &[&str]) {
    let api = dir.join(r"repos\astral-sh\python-build-standalone\tags");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    let rows: Vec<serde_json::Value> = tags
        .iter()
        .map(|t| serde_json::json!({ "name": t }))
        .collect();
    fs::write(api, serde_json::to_string(&rows).expect("json")).expect("tags");
    let rel = dir.join(format!(
        r"astral-sh\python-build-standalone\releases\download\{tag}"
    ));
    let mut sums = String::new();
    for v in versions {
        let name = format!("cpython-{v}+{tag}-{}", crate::tools::python::FLAVOR);
        let file = rel.join(name.replace('+', "%2B"));
        write_tar_gz(&file, &python_entries(v));
        let sha = crate::install::download::sha256_file(&file).expect("sha");
        sums.push_str(&format!("{sha}  {name}\n"));
        sums.push_str(&format!(
            "{}  cpython-{v}+{tag}-x86_64-unknown-linux-gnu-install_only.tar.gz\n",
            "0".repeat(64)
        ));
    }
    fs::write(rel.join("SHA256SUMS"), sums).expect("sums");
}

/// A fake GitHub for uv: `repos\astral-sh\uv\releases` and the zips.
pub fn fake_uv_releases(dir: &Path, versions: &[&str]) {
    let mut rel = Vec::new();
    for v in versions {
        let zip = dir.join(format!(
            r"astral-sh\uv\releases\download\{v}\{}",
            crate::tools::uv::ASSET
        ));
        write_zip(
            &zip,
            &[
                ("uv.exe".to_string(), format!("uv {v}").into_bytes()),
                ("uvx.exe".to_string(), format!("uvx {v}").into_bytes()),
            ],
        );
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        rel.push(serde_json::json!({
            "tag_name": v,
            "prerelease": false,
            "published_at": "2026-12-01T22:25:48Z",
            "assets": [{
                "name": crate::tools::uv::ASSET,
                "browser_download_url": format!("https://github.com/astral-sh/uv/releases/download/{v}/{}", crate::tools::uv::ASSET),
                "size": fs::metadata(&zip).expect("zip").len(),
                "digest": format!("sha256:{sha}")
            }]
        }));
    }
    let api = dir.join(r"repos\astral-sh\uv\releases");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&rel).expect("json")).expect("releases");
}

/// A fake installed Python version (`bin\python\python-<v>-win-x64`), as
/// the install leaves it (`python3.exe`, `Scripts\pip.exe`).
pub fn fake_python_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout.python_dir().join(format!("python-{v}-win-x64"));
    for (name, data) in python_entries(v) {
        let p = dir.join(name.trim_start_matches("python/").replace('/', "\\"));
        fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        fs::write(p, data).expect("file");
    }
    fs::write(dir.join("python3.exe"), format!("python {v}")).expect("python3");
    fs::write(dir.join(r"Scripts\pip.exe"), b"launcher").expect("pip");
    dir
}

/// The fake MySQL release of `v` as zip entries (with its top folder).
pub fn mysql_zip_entries(v: &str) -> Vec<(String, Vec<u8>)> {
    let top = format!("mysql-{v}-winx64");
    let mut e: Vec<(String, Vec<u8>)> =
        ["mysqld.exe", "mysql.exe", "mysqldump.exe", "mysqladmin.exe"]
            .iter()
            .map(|p| {
                let name = p.trim_end_matches(".exe");
                (format!("{top}/bin/{p}"), format!("{name} {v}").into_bytes())
            })
            .collect();
    e.push((format!("{top}/share/english/errmsg.sys"), b"msgs".to_vec()));
    e.push((format!("{top}/LICENSE"), b"GPL".to_vec()));
    e
}

fn md5_of(path: &Path) -> String {
    crate::install::download::hash_file(path, true)
        .expect("hash")
        .1
        .expect("md5")
}

/// A fake `cdn.mysql.com` and the tags of `mysql/mysql-server`: the first
/// version (the newest) in `Downloads\MySQL-8.4`, the others in
/// `archives\mysql-8.4`, each zip with its `.md5`, and the tags of all.
pub fn fake_mysql_server(dir: &Path, versions: &[&str]) {
    let mut tags = Vec::new();
    for (i, v) in versions.iter().enumerate() {
        let folder = if i == 0 {
            r"Downloads\MySQL-8.4"
        } else {
            r"archives\mysql-8.4"
        };
        let file = format!("mysql-{v}-winx64.zip");
        let zip = dir.join(folder).join(&file);
        write_zip(&zip, &mysql_zip_entries(v));
        let md5 = md5_of(&zip);
        fs::write(
            dir.join(folder).join(format!("{file}.md5")),
            format!("{md5}  {file}\n"),
        )
        .expect("md5");
        tags.push(
            serde_json::json!({ "ref": format!("refs/tags/mysql-{v}"), "object": { "sha": "0" } }),
        );
    }
    tags.push(serde_json::json!({ "ref": "refs/tags/mysql-8.4.0-fc40", "object": { "sha": "0" } }));
    let api = dir.join(r"repos\mysql\mysql-server\git\matching-refs\tags\mysql-8.4");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&tags).expect("json")).expect("tags");
}

/// The entries of an EDB PostgreSQL zip (`pgsql\...`), with the folders
/// that are not extracted (pgAdmin 4, the docs).
pub fn postgres_zip_entries(v: &str) -> Vec<(String, Vec<u8>)> {
    let mut e: Vec<(String, Vec<u8>)> = crate::tools::postgres::PROGRAMS
        .iter()
        .map(|p| {
            let name = p.trim_end_matches(".exe");
            (format!("pgsql/bin/{p}"), format!("{name} {v}").into_bytes())
        })
        .collect();
    e.push((
        "pgsql/share/postgresql.conf.sample".into(),
        b"#port = 5432\n".to_vec(),
    ));
    e.push(("pgsql/lib/plpgsql.dll".into(), b"dll".to_vec()));
    e.push((
        "pgsql/pgAdmin 4/runtime/pgAdmin4.exe".into(),
        b"big".to_vec(),
    ));
    e.push((
        "pgsql/doc/postgresql/html/index.html".into(),
        b"doc".to_vec(),
    ));
    e
}

/// A fake EDB: the binaries page linking each `.sha256`, and the zips with
/// their `.sha256` in `postgresql\` (`versions`: `18.7-2`).
pub fn fake_postgres_server(dir: &Path, versions: &[&str]) {
    let mut page = String::from("<html><body>\n");
    for vb in versions {
        let (v, _build) = vb.split_once('-').expect("x.y-build");
        let file = format!("postgresql-{vb}-windows-x64-binaries.zip");
        let zip = dir.join("postgresql").join(&file);
        write_zip(&zip, &postgres_zip_entries(v));
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        fs::write(
            dir.join("postgresql").join(format!("{file}.sha256")),
            format!("{sha}  {file}\n"),
        )
        .expect("sha file");
        page.push_str(&format!(
            "<span>Version {v}</span><a href=\"https://get.enterprisedb.com/postgresql/{file}.sha256\">checksum</a>\n"
        ));
    }
    page.push_str("</body></html>\n");
    fs::create_dir_all(dir).expect("dir");
    fs::write(dir.join("download-postgresql-binaries"), page).expect("page");
}

/// A fake GitHub for `axllent/mailpit` (the API answer and the zips).
pub fn fake_mailpit_releases(dir: &Path, versions: &[&str]) {
    let mut rel = Vec::new();
    for v in versions {
        let zip = dir.join(format!(
            r"axllent\mailpit\releases\download\v{v}\mailpit-windows-amd64.zip"
        ));
        write_zip(
            &zip,
            &[
                (
                    "mailpit.exe".to_string(),
                    format!("mailpit {v} (built as v{v})").into_bytes(),
                ),
                ("LICENSE".to_string(), b"MIT".to_vec()),
                ("README.md".to_string(), b"# Mailpit".to_vec()),
            ],
        );
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        rel.push(serde_json::json!({
            "tag_name": format!("v{v}"),
            "prerelease": false,
            "published_at": "2026-11-17T06:57:50Z",
            "assets": [{
                "name": "mailpit-windows-amd64.zip",
                "browser_download_url": format!("https://github.com/axllent/mailpit/releases/download/v{v}/mailpit-windows-amd64.zip"),
                "size": fs::metadata(&zip).expect("zip").len(),
                "digest": format!("sha256:{sha}")
            }]
        }));
    }
    let api = dir.join(r"repos\axllent\mailpit\releases");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&rel).expect("json")).expect("releases");
}

/// Fake releases of `cloudflare/cloudflared`: the program itself (no zip)
/// with its digest. A version whose name holds `unsigned` has no signature
/// for [`FakeTool`].
pub fn fake_cloudflared_releases(dir: &Path, versions: &[&str]) {
    let mut rel = Vec::new();
    for v in versions {
        let exe = dir.join(format!(
            r"cloudflare\cloudflared\releases\download\{v}\cloudflared-windows-amd64.exe"
        ));
        fs::create_dir_all(exe.parent().expect("parent")).expect("dir");
        fs::write(&exe, format!("cloudflared {v} (fake)")).expect("exe");
        let sha = crate::install::download::sha256_file(&exe).expect("sha");
        rel.push(serde_json::json!({
            "tag_name": v,
            "prerelease": false,
            "published_at": "2026-11-23T13:10:00Z",
            "assets": [{
                "name": "cloudflared-windows-amd64.exe",
                "browser_download_url": format!("https://github.com/cloudflare/cloudflared/releases/download/{v}/cloudflared-windows-amd64.exe"),
                "size": fs::metadata(&exe).expect("exe").len(),
                "digest": format!("sha256:{sha}")
            }]
        }));
    }
    let api = dir.join(r"repos\cloudflare\cloudflared\releases");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&rel).expect("json")).expect("releases");
}

/// Fake releases of `git-for-windows/git`: for each `(tag, version)` (`v2.56.1.windows.2`,
/// `2.56.1.2`) the fake self-extractor `PortableGit-<v>-64-bit.7z.exe` with its
/// digest. The text of the program is `portablegit <v> (fake)`; one in `unsigned`
/// has no signature for [`FakeTool`], which unpacks
/// it as the real one would (`-o<dir> -y`).
pub fn fake_git_releases(dir: &Path, releases: &[(&str, &str)], unsigned: &[&str]) {
    let mut rel = Vec::new();
    for (tag, v) in releases {
        let name = format!("PortableGit-{v}-64-bit.7z.exe");
        let exe = dir.join(format!(
            r"git-for-windows\git\releases\download\{tag}\{name}"
        ));
        fs::create_dir_all(exe.parent().expect("parent")).expect("dir");
        let mark = if unsigned.contains(v) {
            " unsigned"
        } else {
            ""
        };
        fs::write(&exe, format!("portablegit {v} (fake){mark}")).expect("exe");
        let sha = crate::install::download::sha256_file(&exe).expect("sha");
        rel.push(serde_json::json!({
            "tag_name": tag,
            "prerelease": false,
            "published_at": "2026-11-30T09:00:00Z",
            "assets": [{
                "name": name,
                "browser_download_url": format!("https://github.com/git-for-windows/git/releases/download/{tag}/{name}"),
                "size": fs::metadata(&exe).expect("exe").len(),
                "digest": format!("sha256:{sha}")
            }]
        }));
    }
    let api = dir.join(r"repos\git-for-windows\git\releases");
    fs::create_dir_all(api.parent().expect("parent")).expect("api dir");
    fs::write(api, serde_json::to_string(&rel).expect("json")).expect("releases");
}

/// What the fake self-extractor of Git unpacks: the files a PortableGit has
/// that Workbench uses, and an `etc\gitconfig` as the portable package ships it.
fn unpack_fake_git(v: &Version, to: &Path) {
    for (rel, text) in [
        (r"cmd\git.exe", format!("git {v}")),
        (r"mingw64\bin\git-lfs.exe", format!("git-lfs {v}")),
        (r"post-install.bat", "@echo post-install".to_string()),
        (
            r"etc\gitconfig",
            "[core]\n\tsymlinks = false\n\tautocrlf = true\n[credential]\n\thelper = helper-selector\n"
                .to_string(),
        ),
    ] {
        let p = to.join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        fs::write(&p, text).expect("file");
    }
}

/// A fake `getcomposer.org`: the `versions` list (`listed`: the version and
/// whether it is the LTS) and the phars with their `.sha256sum`, also for the
/// `unlisted` versions the site still serves. A phar is the text
/// `composer <v> (fake)`, which [`FakeTool`] runs through `php.exe`.
pub fn fake_composer_server(dir: &Path, listed: &[(&str, bool)], unlisted: &[&str]) {
    let mut entries = Vec::new();
    for (v, lts) in listed {
        entries.push(serde_json::json!({
            "path": format!("/download/{v}/composer.phar"),
            "version": v,
            "min-php": if *lts { 50302 } else { 70205 },
            "lts": lts,
            "maintenance": if *lts { "critical-security" } else { "bugfix" },
            "maintenance-until": if *lts { Some("2026-12-31") } else { None },
        }));
    }
    let versions = serde_json::json!({
        "stable": entries,
        "preview": entries,
        "snapshot": [{"path": "/composer.phar", "version": "591c7d86109cb865ad91b57c470b07fcf3054824",
                      "min-php": 70205, "lts": false}],
        "1": [{"path": "/download/1.10.28/composer.phar", "version": "1.10.28", "min-php": 50300,
               "lts": false, "eol": true}],
    });
    fs::create_dir_all(dir).expect("server dir");
    fs::write(dir.join("versions"), versions.to_string()).expect("versions");
    let all = listed
        .iter()
        .map(|(v, _)| *v)
        .chain(unlisted.iter().copied());
    for v in all {
        let d = dir.join(format!(r"download\{v}"));
        fs::create_dir_all(&d).expect("download dir");
        let phar = d.join("composer.phar");
        fs::write(&phar, format!("composer {v} (fake)")).expect("phar");
        let sha = crate::install::download::sha256_file(&phar).expect("sha");
        fs::write(
            d.join("composer.phar.sha256sum"),
            format!("{sha}  composer.phar\n"),
        )
        .expect("sha256sum");
    }
}

/// The entries of a fake Nginx zip (with its top folder `nginx-<v>/`).
pub fn nginx_zip_entries(v: &str) -> Vec<(String, Vec<u8>)> {
    let top = format!("nginx-{v}");
    vec![
        (
            format!("{top}/nginx.exe"),
            format!("nginx {v}").into_bytes(),
        ),
        (
            format!("{top}/conf/mime.types"),
            b"types {\n    text/html html;\n}\n".to_vec(),
        ),
        (
            format!("{top}/conf/fastcgi.conf"),
            b"fastcgi_param  SCRIPT_FILENAME  $document_root$fastcgi_script_name;\n".to_vec(),
        ),
        (format!("{top}/conf/nginx.conf"), b"events {}\n".to_vec()),
        (format!("{top}/html/index.html"), b"<h1>nginx</h1>".to_vec()),
        (format!("{top}/logs/.keep"), Vec::new()),
        (format!("{top}/temp/.keep"), Vec::new()),
    ]
}

/// A fake `nginx.org/download/`: the listing and the zips.
pub fn fake_nginx_server(dir: &Path, versions: &[&str]) {
    let d = dir.join("download");
    let mut rows = String::new();
    for v in versions {
        let file = format!("nginx-{v}.zip");
        let zip = d.join(&file);
        write_zip(&zip, &nginx_zip_entries(v));
        let size = fs::metadata(&zip).expect("zip").len();
        rows.push_str(&format!(
            "<a href=\"{file}\">{file}</a>                     19-Nov-2026 12:01             {size}\n\
             <a href=\"{file}.asc\">{file}.asc</a>             19-Nov-2026 12:01                 898\n"
        ));
    }
    fs::write(
        d.join("index.html"),
        format!("<html><body><pre><a href=\"../\">../</a>\n{rows}</pre></body></html>"),
    )
    .expect("listing");
}

/// A fake installed Nginx version (`bin\nginx\nginx-<v>`).
pub fn fake_nginx_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout.nginx_dir().join(format!("nginx-{v}"));
    for (name, data) in nginx_zip_entries(v) {
        let rel = name.split_once('/').expect("top").1.replace('/', "\\");
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        fs::write(p, data).expect("file");
    }
    dir
}

/// A fake installed MySQL version (`bin\mysql\mysql-<v>-winx64`).
pub fn fake_mysql_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout.mysql_dir().join(format!("mysql-{v}-winx64"));
    for (name, data) in mysql_zip_entries(v) {
        let rel = name.split_once('/').expect("top").1.replace('/', "\\");
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        fs::write(p, data).expect("file");
    }
    dir
}

/// The files of a fake Temurin zip of `version` (`17.0.21.1`, `8.0.514`),
/// inside its top folder.
pub fn java_zip_entries(version: &str) -> Vec<(String, Vec<u8>)> {
    let v = Version::parse_with_update(version).expect("version");
    let top = format!("jdk-{version}+2");
    let release = [
        "IMPLEMENTOR=\"Eclipse Adoptium\"".to_string(),
        "IMAGE_TYPE=\"JDK\"".to_string(),
        "OS_ARCH=\"x86_64\"".to_string(),
        format!("JAVA_RUNTIME_VERSION=\"{version}+2-LTS\""),
        match v.major {
            8 => format!("JAVA_VERSION=\"1.8.0_{}\"", v.patch),
            _ => format!("JAVA_VERSION=\"{version}\""),
        },
    ]
    .join("\n");
    let mut out = vec![
        (format!("{top}/release"), release.into_bytes()),
        (
            format!("{top}/bin/java.exe"),
            format!("java {version}").into_bytes(),
        ),
        (
            format!("{top}/bin/javac.exe"),
            format!("java {version}").into_bytes(),
        ),
    ];
    if v.major >= 9 {
        out.push((format!("{top}/jmods/java.base.jmod"), b"jmod".to_vec()));
    }
    out
}

/// A fake Adoptium (the API) and the GitHub releases of Temurin under `dir`.
/// `builds` are `(line, lts, version)`; the zip is the one of that version.
pub fn fake_adoptium(dir: &Path, builds: &[(u32, bool, &str)]) {
    let lts: Vec<u32> = builds.iter().filter(|b| b.1).map(|b| b.0).collect();
    let newest = builds.iter().map(|b| b.0).max().expect("a line");
    let info = dir.join(r"v3\info\available_releases");
    fs::create_dir_all(info.parent().expect("parent")).expect("api dir");
    fs::write(
        info,
        serde_json::json!({
            "available_lts_releases": lts,
            "most_recent_feature_release": newest,
        })
        .to_string(),
    )
    .expect("available");
    for (line, _, version) in builds {
        let tag = format!("jdk-{version}%2B2");
        let file = format!(
            "OpenJDK{line}U-jdk_x64_windows_hotspot_{}_2.zip",
            version.replace('.', "_")
        );
        let zip = dir.join(format!(
            r"adoptium\temurin{line}-binaries\releases\download\{tag}\{file}"
        ));
        write_zip(&zip, &java_zip_entries(version));
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        let v = Version::parse_with_update(version).expect("version");
        let answer = serde_json::json!([{
            "version": {
                "major": v.major, "minor": v.minor, "security": v.patch, "patch": v.update,
                "build": 2
            },
            "binary": {
                "architecture": "x64",
                "image_type": "jdk",
                "os": "windows",
                "updated_at": "2026-10-23T10:00:00Z",
                "package": {
                    "name": file,
                    "link": format!(
                        "https://github.com/adoptium/temurin{line}-binaries/releases/download/{tag}/{file}"
                    ),
                    "checksum": sha,
                    "size": fs::metadata(&zip).expect("zip").len()
                }
            }
        }]);
        let assets = dir.join(format!(
            r"v3\assets\latest\{line}\hotspot\architecture_x64_image_type_jdk_os_windows_vendor_eclipse.html"
        ));
        fs::create_dir_all(assets.parent().expect("parent")).expect("api dir");
        fs::write(assets, answer.to_string()).expect("assets");
    }
}

/// A fake installed JDK (`binjavajdk-<v>-win-x64`).
pub fn fake_java_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout.java_dir().join(format!("jdk-{v}-win-x64"));
    for (name, data) in java_zip_entries(v) {
        let rel = name.split_once('/').expect("top").1.replace('/', "\\");
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        fs::write(p, data).expect("file");
    }
    dir
}

/// A fake `sqlite3.exe`: a PE header of `machine` and the version, which
/// [`FakeTool`] prints.
pub fn fake_sqlite_exe(v: &str, machine: u16) -> Vec<u8> {
    let mut b = vec![0u8; 0x40];
    b[..2].copy_from_slice(b"MZ");
    b[0x3c] = 0x40;
    b.extend_from_slice(b"PE\0\0");
    b.extend_from_slice(&machine.to_le_bytes());
    b.extend_from_slice(format!("sqlite {v}\n").as_bytes());
    b
}

/// A fake `www.sqlite.org`: the tools zip of `digits` (`3550000`, version
/// `v`) in `<dir>\2026` and `download.html` with its product data.
pub fn fake_sqlite_server(dir: &Path, digits: &str, v: &str, machine: u16) {
    let file = format!("sqlite-tools-win-x64-{digits}.zip");
    let zip = dir.join("2026").join(&file);
    write_zip(
        &zip,
        &[
            ("sqlite3.exe".to_string(), fake_sqlite_exe(v, machine)),
            ("sqldiff.exe".to_string(), b"sqldiff".to_vec()),
            ("sqlite3_rsync.exe".to_string(), b"rsync".to_vec()),
        ],
    );
    let size = fs::metadata(&zip).expect("zip").len();
    let sha3 = crate::install::download::sha3_256_file(&zip).expect("sha3");
    fs::write(
        dir.join("download.html"),
        format!(
            "<html><!-- Download product data for scripts to read\n\
             PRODUCT,VERSION,RELATIVE-URL,SIZE-IN-BYTES,SHA3-HASH\n\
             PRODUCT,{v},2026/{file},{size},{sha3}\n --></html>\n"
        ),
    )
    .expect("download.html");
}

/// A fake installed SQLite (`bin\sqlite\sqlite-<v>-win-x64`).
pub fn fake_sqlite_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = crate::tools::Tool::Sqlite
        .dir(layout)
        .join(format!("sqlite-{v}-win-x64"));
    fs::create_dir_all(&dir).expect("sqlite dir");
    fs::write(dir.join("sqlite3.exe"), fake_sqlite_exe(v, 0x8664)).expect("exe");
    dir
}

/// A fake installed PostgreSQL version (`bin\postgresql\postgresql-<v>-windows-x64`).
pub fn fake_postgres_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout
        .postgres_dir()
        .join(format!("postgresql-{v}-windows-x64"));
    for (name, data) in postgres_zip_entries(v) {
        let rel = name.split_once('/').expect("top").1.replace('/', "\\");
        if rel.starts_with("pgAdmin 4") || rel.starts_with("doc") {
            continue;
        }
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("dir");
        fs::write(p, data).expect("file");
    }
    dir
}

/// A fake installed Mailpit version (`bin\mailpit\mailpit-<v>-win-x64`).
pub fn fake_mailpit_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout.mailpit_dir().join(format!("mailpit-{v}-win-x64"));
    fs::create_dir_all(&dir).expect("mailpit dir");
    fs::write(
        dir.join("mailpit.exe"),
        format!("mailpit {v} (built as v{v})"),
    )
    .expect("exe");
    dir
}

/// A fake installed Node version (`bin\node\node-v<v>-win-x64`).
pub fn fake_node_install(
    layout: &crate::layout::Layout,
    v: &str,
    globals: &[&str],
) -> std::path::PathBuf {
    let dir = layout.node_dir().join(format!("node-v{v}-win-x64"));
    fs::create_dir_all(dir.join(r"node_modules\npm\bin")).expect("node dir");
    fs::write(dir.join("node.exe"), format!("node {v}")).expect("node.exe");
    fs::write(
        dir.join(r"node_modules\npm\package.json"),
        r#"{"version":"11.13.0"}"#,
    )
    .expect("npm");
    fs::write(dir.join(r"node_modules\npm\bin\npm-cli.js"), "//").expect("cli");
    for g in globals {
        fs::create_dir_all(dir.join("node_modules").join(g.replace('/', "\\"))).expect("global");
    }
    dir
}

/// A fake installed pnpm version (`bin\pnpm\pnpm-<v>-win-x64`).
pub fn fake_pnpm_install(layout: &crate::layout::Layout, v: &str) -> std::path::PathBuf {
    let dir = layout.pnpm_dir().join(format!("pnpm-{v}-win-x64"));
    fs::create_dir_all(&dir).expect("pnpm dir");
    fs::write(dir.join("pnpm.exe"), format!("pnpm {v}")).expect("pnpm.exe");
    dir
}

/// Answers like the real `node.exe`, npm and `pnpm.exe`.
#[derive(Default)]
pub struct FakeTool;

fn ok(stdout: String) -> Result<Output> {
    Ok(Output {
        code: 0,
        stdout,
        stderr: String::new(),
    })
}

fn fail(stderr: &str) -> Result<Output> {
    Ok(Output {
        code: 1,
        stdout: String::new(),
        stderr: stderr.to_string(),
    })
}

/// `node 26.13.1` -> 26.13.1 (`mysqld 8.4.13.1`: four numbers).
fn exe_version(exe: &Path) -> Option<Version> {
    // The fake sqlite3.exe has a binary PE header before its text.
    if exe
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("sqlite3.exe"))
    {
        let t = String::from_utf8_lossy(&fs::read(exe).ok()?).into_owned();
        let v = t
            .split_once("sqlite ")?
            .1
            .split_whitespace()
            .next()?
            .to_string();
        return Version::parse_with_update(&v);
    }
    let t = fs::read_to_string(exe).ok()?;
    let v = t.split_whitespace().nth(1)?;
    Version::parse_with_update(v).or_else(|| Version::parse_short(v))
}

impl Runner for FakeTool {
    fn run(&self, exe: &Path, args: &[String], env: &[(String, String)]) -> Result<Output> {
        let Some(v) = exe_version(exe) else {
            return fail("not a program");
        };
        let name = exe
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let dir = exe.parent().expect("exe dir");
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        match (name.as_str(), &a[..]) {
            ("node.exe", ["-v"]) => ok(format!("v{v}\r\n")),
            ("sqlite3.exe", ["-version"]) => {
                ok(format!("{v} 2026-01-01 00:00:00 abc (64-bit)\r\n"))
            }
            // Yarn (phase 19): the version of its package.json.
            ("node.exe", [js, "--version"]) if js.ends_with("yarn.js") => {
                let pkg = Path::new(js)
                    .parent()
                    .and_then(Path::parent)
                    .expect("yarn dir");
                let p: serde_json::Value = serde_json::from_str(
                    &fs::read_to_string(pkg.join("package.json")).unwrap_or_default(),
                )
                .unwrap_or_default();
                ok(format!("{}\n", p["version"].as_str().unwrap_or("")))
            }
            ("node.exe", [cli, rest @ ..]) if cli.ends_with("npm-cli.js") => {
                let pkg = Path::new(cli)
                    .parent()
                    .and_then(Path::parent)
                    .expect("npm dir");
                let npm: serde_json::Value = serde_json::from_str(
                    &fs::read_to_string(pkg.join("package.json")).unwrap_or_default(),
                )
                .unwrap_or_default();
                match rest {
                    ["-v", ..] => ok(format!("{}\n", npm["version"].as_str().unwrap_or(""))),
                    ["config", "get", "cache", ..] => {
                        let rc = fs::read_to_string(dir.join(r"etc\npmrc")).unwrap_or_default();
                        let cache = rc
                            .lines()
                            .find_map(|l| l.trim().strip_prefix("cache=").map(str::to_string))
                            .unwrap_or_else(|| r"C:\Users\x\AppData\Local\npm-cache".into());
                        ok(format!("{cache}\n"))
                    }
                    _ => fail("unknown npm command"),
                }
            }
            ("mysqld.exe", ["--version"]) => ok(format!(
                "{} Ver {}.{}.{} for Win64 on x86_64 (MySQL Community Server - GPL)\r\n",
                exe.display(),
                v.major,
                v.minor,
                v.patch
            )),
            // Java (phase 20): like the real ones, `java` prints on stderr
            // and Java 8 numbers itself `1.8.0_<update>`.
            ("java.exe", ["-version"]) => {
                let printed = if v.major == 8 {
                    format!("1.8.0_{}", v.patch)
                } else {
                    v.to_string()
                };
                Ok(Output {
                    code: 0,
                    stdout: String::new(),
                    stderr: format!("openjdk version \"{printed}\" 2026-10-20\n"),
                })
            }
            ("javac.exe", ["-version"]) => ok(format!("javac {v}\n")),
            ("postgres.exe", ["--version"]) => ok(format!("postgres (PostgreSQL) {v}\n")),
            // Like the real one: the version on stderr.
            ("cloudflared.exe", ["--version"]) => Ok(Output {
                code: 0,
                stdout: String::new(),
                stderr: format!("cloudflared version {v} (built 2026-11-23-1310 UTC)\n"),
            }),
            ("cloudflared.exe", ["tunnel", "--help"]) => ok(format!(
                "NAME:\n   cloudflared tunnel\n\nOPTIONS:\n{}\n",
                crate::tools::cloudflared::OPTIONS
                    .iter()
                    .map(|o| format!("   {o} value   An option"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )),
            ("mailpit.exe", ["-h"]) => ok(format!(
                "Usage:\n  mailpit [flags]\n\nFlags:\n{}\n",
                crate::tools::mailpit::OPTIONS
                    .iter()
                    // As Mailpit 1.34 prints them: switches with
                    // `[=true|false]`, values with their type.
                    .map(|o| match *o {
                        "--database" => "  -d, --database string        Database".to_string(),
                        "--smtp" | "--listen" => format!("      {o} string   Bind"),
                        "--max" => "  -m, --max int   Max number of messages".to_string(),
                        _ => format!("      {o}[=true|false]   A switch"),
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            )),
            // nginx -t of a configuration: accepted (on stderr, like the real one).
            ("nginx.exe", ["-t", ..]) => Ok(Output {
                code: 0,
                stdout: String::new(),
                stderr: "nginx: the configuration file syntax is ok\r\nnginx: configuration file test is successful\r\n".into(),
            }),
            // Like the real one: the version on stderr.
            ("nginx.exe", ["-v"]) => Ok(Output {
                code: 0,
                stdout: String::new(),
                stderr: format!("nginx version: nginx/{v}\r\n"),
            }),
            ("python.exe" | "python3.exe", ["-V"]) => ok(format!("Python {v}\r\n")),
            ("python.exe", ["-I", "-c", script]) if *script == crate::tools::python::MODULES_SCRIPT => {
                if dir.join(r"Lib\site-packages\pip").is_dir() {
                    ok(
                        "ssl OpenSSL 3.5.5 27 Jan 2026\nsqlite 3.50.4\nvenv ok\npip 25.0.1\n"
                            .into(),
                    )
                } else {
                    fail("ModuleNotFoundError: No module named 'pip'")
                }
            }
            ("python.exe", ["-I", "-c", script, target, scripts, line])
                if *script == crate::tools::python::LAUNCHERS_SCRIPT =>
            {
                let s = Path::new(scripts);
                let mut out = String::new();
                for n in ["pip", "pip3", &format!("pip{line}")] {
                    let f = s.join(format!("{n}.exe"));
                    fs::write(&f, format!("launcher {target}")).expect("launcher");
                    out.push_str(&format!("{}\n", f.display()));
                }
                ok(out)
            }
            // `php composer.phar --version`: the phar is `composer <v> (fake)`.
            ("php.exe", [phar, "--version", ..]) if phar.ends_with(".phar") => {
                let text = fs::read_to_string(phar).unwrap_or_default();
                match text.split_whitespace().nth(1) {
                    Some(pv) => ok(format!("Composer version {pv} 2026-11-10 12:00:00\n")),
                    None => fail("not a phar"),
                }
            }
            // The fake self-extractor of the PortableGit: `-o<dir> -y`.
            (n, [out, "-y"]) if n.ends_with(".7z.exe") && out.starts_with("-o") => {
                unpack_fake_git(&v, Path::new(&out[2..]));
                ok(String::new())
            }
            ("git.exe", ["--version"]) => ok(format!(
                "git version {}.{}.{}.windows.{}\n",
                v.major,
                v.minor,
                v.patch,
                v.update.max(1)
            )),
            ("git.exe", ["lfs", "version"]) => {
                if dir.parent().is_some_and(|p| p.join(r"mingw64\bin\git-lfs.exe").is_file()) {
                    ok("git-lfs/3.8.1 (fake; windows amd64)\n".into())
                } else {
                    fail("git: 'lfs' is not a git command")
                }
            }
            ("bun.exe", ["--version"]) => ok(format!("{v}\n")),
            ("deno.exe", ["--version"]) => ok(format!(
                "deno {v} (stable, release, x86_64-pc-windows-msvc)\nv8 14.0.0\ntypescript 5.9.0\n"
            )),
            ("uv.exe", ["--version"]) => ok(format!(
                "uv {v} (fake 2026-12-01 x86_64-pc-windows-msvc)\n"
            )),
            ("pnpm.exe", ["-v"]) => {
                if env.iter().any(|(k, _)| k == "PNPM_HOME") {
                    ok(format!("{v}\n"))
                } else {
                    fail("PNPM_HOME is not set")
                }
            }
            _ => fail("unknown command"),
        }
    }

    fn file_version(&self, exe: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(exe_version(exe).map(|v| {
            (
                v.major as u16,
                v.minor as u16,
                v.patch as u16,
                v.update as u16,
            )
        }))
    }

    /// The fake cloudflared is "signed by Cloudflare" unless its text says
    /// `unsigned`; nothing else is signed.
    fn signer(&self, exe: &Path) -> Result<Option<String>> {
        let t = fs::read_to_string(exe).unwrap_or_default();
        Ok(if t.contains("unsigned") {
            None
        } else if t.starts_with("cloudflared ") {
            Some("Cloudflare, Inc.".to_string())
        } else if t.starts_with("bun ") {
            Some("Codeblog CORP".to_string())
        } else if t.starts_with("deno ") {
            Some("Deno Land Inc.".to_string())
        } else if t.starts_with("java ") {
            Some("Eclipse Foundation, Inc.".to_string())
        } else if t.starts_with("portablegit ") {
            Some("Johannes Schindelin".to_string())
        } else {
            None
        })
    }
}

/// Each release downloads to a file that `tools::packages` maps back to its
/// version folder.
pub fn assert_package_owner(releases: &[crate::tools::ToolRelease]) {
    let l = crate::layout::Layout::new(r"C:workbench-test");
    assert!(!releases.is_empty());
    for r in releases {
        assert_eq!(
            crate::tools::packages::owner(&l, &r.zip_path(&l)),
            Some((r.tool.key(), r.name.clone())),
            "{}",
            r.file
        );
    }
}

/// What a fake `Workbench.exe` says, read by the fake runner of the tests of
/// the update: the product, the numbers of its version and who signed it.
pub fn fake_workbench_exe(product: &str, version: &str, signer: &str) -> Vec<u8> {
    format!("{product}|{version}|{signer}").into_bytes()
}

/// The releases of Workbench itself (phase 24), as a folder for
/// [`crate::install::download::DirFetcher`]: the answer of the GitHub API and,
/// for each tag, the zip, the two executables and `SHA256SUMS`.
pub fn fake_workbench_releases(dir: &Path, tags: &[&str]) {
    use sha2::{Digest, Sha256};
    let sha = |b: &[u8]| crate::util::hex(&Sha256::digest(b));
    let mut rows = Vec::new();
    for tag in tags {
        let v = tag.trim_start_matches('v');
        let base = v.split('-').next().expect("base");
        let app = fake_workbench_exe("Workbench", base, "");
        let wb = format!("wb {v}").into_bytes();
        let notices = b"notices".to_vec();
        let out = dir
            .join(r"guuhgalvao\workbench\releases\download")
            .join(tag);
        fs::create_dir_all(&out).expect("release dir");
        let name = format!("workbench-{v}.zip");
        super::write_zip(
            &out.join(&name),
            &[
                ("Workbench.exe".into(), app.clone()),
                ("bin/wb/wb.exe".into(), wb.clone()),
                ("bin/wb/LICENSE.txt".into(), b"MIT".to_vec()),
                ("bin/wb/THIRD-PARTY-NOTICES.txt".into(), notices.clone()),
            ],
        );
        let zip = fs::read(out.join(&name)).expect("zip");
        let sums = format!(
            "{}  THIRD-PARTY-NOTICES.txt\n{}  wb.exe\n{}  {name}\n{}  Workbench.exe\n",
            sha(&notices),
            sha(&wb),
            sha(&zip),
            sha(&app)
        );
        fs::write(out.join("SHA256SUMS"), &sums).expect("sums");
        fs::write(out.join("wb.exe"), &wb).expect("wb.exe");
        fs::write(out.join("Workbench.exe"), &app).expect("Workbench.exe");
        rows.push(serde_json::json!({
            "tag_name": tag,
            "prerelease": v.contains('-'),
            "draft": false,
            "published_at": "2026-12-20T12:00:00Z",
            "body": format!("### Features\r\n- what is new in {v}"),
            "assets": [
                { "name": name, "size": zip.len(), "digest": format!("sha256:{}", sha(&zip)) },
                { "name": "SHA256SUMS", "size": sums.len(),
                  "digest": format!("sha256:{}", sha(sums.as_bytes())) },
            ],
        }));
    }
    let api = dir.join(r"repos\guuhgalvao\workbench\releases");
    fs::create_dir_all(&api).expect("api dir");
    fs::write(
        api.join("index.json"),
        serde_json::to_string(&rows).expect("json"),
    )
    .expect("releases");
}
