//! Fake PHP zips, a fake download server folder and a fake `php.exe`.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use super::TEMPLATE_INI;
use crate::php::install::PhpRunner;
use crate::php::version::{BuildName, parse_dir_name};
use crate::platform::exec::Output;

/// The synthetic template adapted to the real differences per minor:
/// 7.4 has `gd2`, no `;zend_extension=opcache` and no `zip` line (compiled
/// in); 8.5 has `exif` before `mbstring` and no OPcache line (compiled in).
pub fn template_for(name: &str) -> String {
    let t = TEMPLATE_INI.replace("\r\n", "\n");
    if name.starts_with("php-7.4") {
        t.replace(";extension=gd\n", ";extension=gd2\n")
            .replace(";zend_extension=opcache\n", "")
            .replace(";extension=zip\n", "")
    } else if name.starts_with("php-8.5") {
        t.replace(
            ";extension=exif      ; Must be after mbstring as it depends on it\n",
            "",
        )
        .replace(";extension=curl\n", ";extension=curl\n;extension=exif\n")
        .replace(";zend_extension=opcache\n", "")
    } else {
        t
    }
}

/// What `php -n -m` lists for a build of this name.
pub fn builtins_for(name: &str) -> Vec<String> {
    let mut m: Vec<String> = ["core", "date", "standard", "json"]
        .map(String::from)
        .to_vec();
    if name.starts_with("php-7.4") || name.starts_with("php-8.0") {
        m.push("zip".into());
    }
    if name.starts_with("php-8.5") {
        m.push("zend opcache".into());
    }
    m
}

/// Writes a zip (stored, no compression).
pub fn write_zip(path: &Path, files: &[(String, Vec<u8>)]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("create zip dir");
    let mut z = zip::ZipWriter::new(fs::File::create(path).expect("create zip"));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in files {
        z.start_file(name.as_str(), opts).expect("zip entry");
        z.write_all(data).expect("zip data");
    }
    z.finish().expect("finish zip");
}

/// A fake PHP zip: `php.exe`, the NTS core DLL, the templates and the
/// extension DLLs of a real build (no msgpack).
pub fn fake_php_zip(path: &Path, name: &str) {
    let core = if name.starts_with("php-7.") {
        "php7.dll"
    } else {
        "php8.dll"
    };
    let mut files = vec![
        ("php.exe".to_string(), b"MZ".to_vec()),
        (core.to_string(), Vec::new()),
        (
            "php.ini-development".to_string(),
            template_for(name).into_bytes(),
        ),
        (
            "php.ini-production".to_string(),
            template_for(name).into_bytes(),
        ),
    ];
    let mut exts = vec![
        "curl",
        "fileinfo",
        "intl",
        "mbstring",
        "exif",
        "mysqli",
        "openssl",
        "pdo_mysql",
        "pdo_pgsql",
        "pdo_sqlite",
        "pgsql",
        "sodium",
        "sqlite3",
        "xsl",
        "opcache",
        "sockets",
        "ffi",
    ];
    exts.push(if name.starts_with("php-7.4") {
        "gd2"
    } else {
        "gd"
    });
    if !name.starts_with("php-7.4") {
        exts.push("zip");
    }
    for e in exts {
        files.push((format!("ext/php_{e}.dll"), Vec::new()));
    }
    write_zip(path, &files);
}

fn compiler_for(minor: &str) -> &'static str {
    match minor {
        "7.4" => "vc15",
        "8.0" | "8.1" | "8.2" | "8.3" => "vs16",
        _ => "vs17",
    }
}

fn row(file: &str, size: &str) -> String {
    format!(
        "<tr><td valign=\"top\"></td><td><a href=\"{file}\">{file}</a></td><td align=\"right\">2026-10-21 13:49  </td><td align=\"right\"> {size}</td><td>&nbsp;</td></tr>\n"
    )
}

/// A fake download server folder (for [`crate::install::download::DirFetcher`]):
/// zips of `latest` (in `releases.json`) and `archived` (in the archives
/// listing, each with an SPDX file), and msgpack 3.0.1 zips for `pecl_minors`.
pub fn fake_catalog(dir: &Path, latest: &[&str], archived: &[&str], pecl_minors: &[&str]) {
    fs::create_dir_all(dir).expect("create server dir");
    let mut releases = serde_json::Map::new();
    for name in latest {
        let zip = dir.join(format!("{name}.zip"));
        fake_php_zip(&zip, name);
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        let b = parse_dir_name(name).expect("build name");
        let mut entry = serde_json::Map::new();
        entry.insert("version".into(), b.version.to_string().into());
        entry.insert(
            format!("nts-{}-x64", b.compiler),
            serde_json::json!({
                "mtime": "2026-10-26T13:05:45+00:00",
                "zip": { "path": format!("{name}.zip"), "size": "1MB", "sha256": sha }
            }),
        );
        releases.insert(b.version.minor_str(), entry.into());
    }
    fs::write(
        dir.join("releases.json"),
        serde_json::to_string_pretty(&releases).expect("json"),
    )
    .expect("write releases.json");
    let mut html = String::from("<html><body><table>\n");
    for name in archived {
        let zip_name = format!("{name}.zip");
        let zip = dir.join(&zip_name);
        fake_php_zip(&zip, name);
        let sha = crate::install::download::sha256_file(&zip).expect("sha");
        html.push_str(&row(&zip_name, "1M"));
        html.push_str(&row(&format!("{zip_name}.spdx.json"), "90K"));
        let spdx = serde_json::json!({
            "spdxVersion": "SPDX-2.3",
            "packages": [
                { "packageFileName": "ICU-72.1-1-vs16-x64.zip" },
                { "packageFileName": zip_name, "checksums": [{ "algorithm": "SHA256", "checksumValue": sha }] }
            ]
        });
        fs::write(
            dir.join(format!("{zip_name}.spdx.json")),
            serde_json::to_string(&spdx).expect("json"),
        )
        .expect("write spdx");
    }
    html.push_str("</table></body></html>\n");
    fs::write(dir.join("archives.html"), html).expect("write archives.html");
    for minor in pecl_minors {
        let zip = dir.join(format!(
            "php_msgpack-3.0.1-{minor}-nts-{}-x64.zip",
            compiler_for(minor)
        ));
        write_zip(
            &zip,
            &[
                ("php_msgpack.dll".to_string(), Vec::new()),
                ("LICENSE".to_string(), b"BSD".to_vec()),
            ],
        );
    }
}

/// A fake `php.exe`: answers `-n -v`, `-n -m` and `-m` from the folder
/// name, the php.ini and the DLLs in `ext`, as the real one would.
#[derive(Default)]
pub struct FakePhp {
    /// `php -v` says ZTS.
    pub not_nts: bool,
    /// `php -m` prints a startup warning.
    pub startup_warning: bool,
}

fn dir_name(exe: &Path) -> String {
    exe.parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn build_of(exe: &Path) -> BuildName {
    let name = dir_name(exe);
    parse_dir_name(&name).unwrap_or_else(|| panic!("fake php in {name}"))
}

fn module_list(mods: &[String], zend: &[String]) -> String {
    let mut s = String::from("[PHP Modules]\n");
    for m in mods {
        s.push_str(m);
        s.push('\n');
    }
    s.push_str("\n[Zend Modules]\n");
    for z in zend {
        s.push_str(z);
        s.push('\n');
    }
    s
}

impl PhpRunner for FakePhp {
    fn run(&self, exe: &Path, args: &[String]) -> crate::Result<Output> {
        let b = build_of(exe);
        let builtins = builtins_for(&dir_name(exe));
        let builtin_zend: Vec<String> = builtins
            .iter()
            .filter(|m| m.starts_with("zend "))
            .cloned()
            .collect();
        if args == ["-n", "-v"] {
            let ts = if self.not_nts { "ZTS" } else { "NTS" };
            return Ok(Output {
                code: 0,
                stdout: format!(
                    "PHP {} (cli) (built: Oct 26 2026 09:48:51) ({ts} Visual C++ 2019 x64)\nCopyright (c) The PHP Group\n",
                    b.version.release_str()
                ),
                stderr: String::new(),
            });
        }
        if args == ["-n", "-m"] {
            return Ok(Output {
                code: 0,
                stdout: module_list(&builtins, &builtin_zend),
                stderr: String::new(),
            });
        }
        assert_eq!(
            args.last().map(String::as_str),
            Some("-m"),
            "fake php: {args:?}"
        );
        let dir = exe.parent().expect("dir");
        let mut ini_path = dir.join("php.ini");
        let mut ext_dir: Option<PathBuf> = None;
        for w in args.windows(2) {
            match w[0].as_str() {
                "-c" => ini_path = PathBuf::from(&w[1]),
                "-d" => {
                    if let Some(v) = w[1].strip_prefix("extension_dir=") {
                        ext_dir = Some(PathBuf::from(v));
                    }
                }
                _ => {}
            }
        }
        let ini = crate::php::ini::parse(&fs::read_to_string(&ini_path).unwrap_or_default());
        let ext_dir = ext_dir
            .or_else(|| ini.get("extension_dir").map(PathBuf::from))
            .unwrap_or_else(|| dir.join("ext"));
        let mut mods = builtins.clone();
        let mut zend = builtin_zend;
        let mut stderr = String::new();
        for e in ini.extensions() {
            if ext_dir.join(format!("php_{e}.dll")).is_file() {
                mods.push(if e == "gd2" { "gd".into() } else { e });
            } else {
                stderr.push_str(&format!(
                    "PHP Warning:  PHP Startup: Unable to load dynamic library '{e}'\n"
                ));
            }
        }
        for z in ini.zend_extensions() {
            if ext_dir.join(format!("php_{z}.dll")).is_file() {
                mods.push(format!("zend {z}"));
                zend.push(format!("zend {z}"));
            } else {
                stderr.push_str(&format!(
                    "PHP Warning:  Failed loading Zend extension '{z}'\n"
                ));
            }
        }
        if self.startup_warning {
            stderr
                .push_str("PHP Warning:  Module \"curl\" is already loaded in Unknown on line 0\n");
        }
        Ok(Output {
            code: 0,
            stdout: module_list(&mods, &zend),
            stderr,
        })
    }

    fn file_version(&self, exe: &Path) -> crate::Result<Option<(u16, u16, u16, u16)>> {
        let v = build_of(exe).version;
        Ok(Some((v.major, v.minor, v.patch, 0)))
    }
}
