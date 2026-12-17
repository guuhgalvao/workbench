//! cloudflared (phase 13): the client of the Cloudflare Quick Tunnel
//! (Apache-2.0, `cloudflare/cloudflared`), behind "Compartilhar".
//!
//! - **Catalog:** the GitHub releases (API), tagged `<yyyy>.<m>.<n>`, asset
//!   `cloudflared-windows-amd64.exe` (the program itself, no zip). The
//!   SHA-256 is the `digest` of the asset; releases without it are not
//!   installable. The program must also carry a valid Authenticode
//!   signature of Cloudflare.
//! - **Folders:** `bin\cloudflared\cloudflared-<v>-win-x64\cloudflared.exe`
//!   and the `bin\cloudflared\current` junction. Not in the PATH.
//! - **Quick Tunnel:** `cloudflared tunnel --url http://127.0.0.1:<port>`,
//!   no account and no credentials. The public URL
//!   (`https://<words>.trycloudflare.com`) is printed in the log; it dies
//!   with the process. Nothing is read from or written to
//!   `%USERPROFILE%\.cloudflared`: the process gets `USERPROFILE` and `HOME`
//!   pointing to `data\cloudflared`.
//! - **No self-update:** there is none on Windows; `--no-autoupdate` is
//!   passed anyway.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::install::github;
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{self, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check};
use crate::util::semver::Version;

/// The releases of `cloudflare/cloudflared` (newest first).
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/cloudflare/cloudflared/releases?per_page=30";
/// The Windows x64 asset of a release.
pub const ASSET: &str = "cloudflared-windows-amd64.exe";
/// Who signs the program (the simple display name of the certificate).
pub const SIGNER: &str = "Cloudflare";

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "cloudflared",
    label: "cloudflared",
    exe: "cloudflared.exe",
    prefix: "cloudflared-",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: false,
    hooks: &CloudflaredHooks,
};

/// The options of [`tunnel_args`]: `cloudflared tunnel --help` must list them.
pub const OPTIONS: [&str; 4] = ["--url", "--no-autoupdate", "--loglevel", "--allowed-mail"];

/// The line of the log that says the tunnel reached the edge.
pub const READY_LINE: &str = "Registered tunnel connection";

/// The arguments of a Quick Tunnel to `http://127.0.0.1:<port>`.
/// `allowed_mail`: the addresses (or `*@domain`) that get a PIN by e-mail;
/// empty, anyone with the link opens it.
pub fn tunnel_args(port: u16, allowed_mail: &[String]) -> Vec<String> {
    let mut a = vec![
        "tunnel".to_string(),
        "--no-autoupdate".into(),
        "--loglevel".into(),
        "info".into(),
        "--url".into(),
        format!("http://127.0.0.1:{port}"),
    ];
    for m in allowed_mail {
        a.push("--allowed-mail".into());
        a.push(m.clone());
    }
    a
}

/// The environment of the tunnel: the home folder in `data\cloudflared`,
/// so a `config.yml` or a `cert.pem` of the user never applies.
pub fn tunnel_env(layout: &Layout) -> Vec<(String, String)> {
    let home = layout.cloudflared_home().display().to_string();
    vec![
        ("USERPROFILE".into(), home.clone()),
        ("HOME".into(), home),
        // No `TUNNEL_*` of the user environment changes the command.
        ("TUNNEL_ORIGIN_CERT".into(), String::new()),
    ]
}

/// The public URL in a line of the log (`https://<name>.trycloudflare.com`),
/// never the API host (`api.trycloudflare.com`, in the errors).
pub fn public_url(line: &str) -> Option<String> {
    let mut rest = line;
    while let Some(i) = rest.find("https://") {
        let tail = &rest[i + 8..];
        let host: String = tail
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.')
            .collect();
        let host = host.to_ascii_lowercase();
        if let Some(name) = host.strip_suffix(".trycloudflare.com")
            && !name.is_empty()
            && name != "api"
            && !name.contains('.')
        {
            return Some(format!("https://{host}"));
        }
        rest = tail;
    }
    None
}

/// What went wrong, in a line of the log, said plainly (for the screen).
pub fn known_problem(line: &str) -> Option<&'static str> {
    let l = line.to_ascii_lowercase();
    if l.contains("429") || l.contains("too many requests") {
        Some("rate-limited")
    } else if l.contains("failed to request quick tunnel")
        || l.contains("failed to unmarshal quick tunnel")
    {
        Some("quick-tunnel-refused")
    } else if l.contains("config.yml") && l.contains("quick tunnel") {
        Some("config-file")
    } else {
        None
    }
}

/// Parses the GitHub API answer into releases, newest first.
pub fn parse_releases(text: &str) -> Result<Vec<ToolRelease>> {
    Ok(github::assets(text, RELEASES_URL, ASSET)?
        .into_iter()
        .map(|a| tools::release_of(Tool::Cloudflared, ASSET, a))
        .collect())
}

/// Loads the catalog (cache `data\downloads\catalog\cloudflared\releases.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Cloudflared.catalog_dir(layout),
        "releases.json",
        RELEASES_URL,
        fetcher,
        refresh,
        |t| parse_releases(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Cloudflared,
        releases: match &c.text {
            Some(t) => parse_releases(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// The program the tunnels run: the active version (`current`), or else
/// the newest installed one. `None` when there is none.
pub fn exe(layout: &Layout) -> Result<Option<PathBuf>> {
    let link = Tool::Cloudflared.current_link(layout).join(SPEC.exe);
    if link.is_file() {
        return Ok(Some(link));
    }
    let found = tools::discover(layout, Tool::Cloudflared)?;
    Ok(found.installs.first().map(|i| i.exe()))
}

/// `cloudflared.exe` exists, is signed by Cloudflare, prints its version
/// and lists the options of the tunnel. Returns the version line.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join(SPEC.exe);
    if !exe.is_file() {
        return Err(check(name, "cloudflared.exe not found"));
    }
    match runner.signer(&exe)? {
        Some(s) if s.contains(SIGNER) => {}
        Some(s) => {
            return Err(check(
                name,
                format!("cloudflared.exe is signed by {s}, not {SIGNER}"),
            ));
        }
        None => {
            return Err(check(
                name,
                "cloudflared.exe has no valid Authenticode signature",
            ));
        }
    }
    let out = runner.run(&exe, &["--version".into()], &[])?;
    let line = format!("{}{}", out.stdout, out.stderr)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if out.code != 0 || !line.contains(&format!("version {v}")) {
        return Err(check(
            name,
            format!("cloudflared --version says \"{line}\", not {v}"),
        ));
    }
    let help = runner.run(&exe, &["tunnel".into(), "--help".into()], &[])?;
    let text = format!("{}{}", help.stdout, help.stderr);
    let missing: Vec<&str> = OPTIONS
        .iter()
        .copied()
        .filter(|o| {
            !text
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .any(|w| w == *o)
        })
        .collect();
    if !missing.is_empty() {
        return Err(check(
            name,
            format!(
                "cloudflared tunnel --help does not list {}",
                missing.join(", ")
            ),
        ));
    }
    Ok(line)
}

struct CloudflaredHooks;

impl Hooks for CloudflaredHooks {
    /// A tunnel runs the active version.
    fn running(&self, dir: &Path, last: bool) -> Vec<u32> {
        if !last {
            return Vec::new();
        }
        crate::platform::winproc::running_under(dir, &["cloudflared.exe"])
    }

    fn in_use_hint(&self) -> &'static str {
        "a site is shared: stop sharing first (wb share <site> --stop)"
    }

    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn verifiable(&self, r: &ToolRelease) -> bool {
        r.sha256.is_some()
    }

    fn expect(&self, _: &Layout, _: &dyn Fetcher, r: &ToolRelease) -> Result<(Expect, String)> {
        tools::digest_expect(r)
    }

    fn single_file(&self) -> bool {
        true
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|v| (v, None))
    }
}

/// An error of a tunnel that cannot start (for the CLI and the app).
pub fn not_installed() -> Error {
    Error::BadData {
        what: "cloudflared".into(),
        message: "cloudflared is not installed (wb cloudflared install latest --apply)".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of a real Quick Tunnel start (the format of cloudflared 2025-2026).
    const START: &str = r#"2026-12-01T12:00:00Z INF Thank you for trying Cloudflare Tunnel. Doing so, without a Cloudflare account, is a quick way to experiment and try it out.
2026-12-01T12:00:00Z INF Requesting new quick Tunnel on trycloudflare.com...
2026-12-01T12:00:02Z INF +--------------------------------------------------------------------------------------------+
2026-12-01T12:00:02Z INF |  Your quick Tunnel has been created! Visit it at (it may take some time to be reachable):  |
2026-12-01T12:00:02Z INF |  https://Gentle-Orange-Paper-Lakes.trycloudflare.com                                       |
2026-12-01T12:00:02Z INF +--------------------------------------------------------------------------------------------+
2026-12-01T12:00:03Z INF Registered tunnel connection connIndex=0 connection=x event=0 ip=198.41.192.7 location=ams01 protocol=quic"#;

    #[test]
    fn reads_the_public_url_and_not_the_api() {
        let urls: Vec<String> = START.lines().filter_map(public_url).collect();
        assert_eq!(
            urls,
            ["https://gentle-orange-paper-lakes.trycloudflare.com"]
        );
        assert!(START.lines().any(|l| l.contains(READY_LINE)));
        let err = r#"ERR Error unmarshaling QuickTunnel response: error="failed to request quick Tunnel: Post \"https://api.trycloudflare.com/tunnel\": 429 Too Many Requests""#;
        assert_eq!(public_url(err), None);
        assert_eq!(known_problem(err), Some("rate-limited"));
        assert_eq!(public_url("see https://example.com/x"), None);
        assert_eq!(public_url("https://a.b.trycloudflare.com"), None);
    }

    #[test]
    fn the_tunnel_goes_to_localhost_only() {
        let a = tunnel_args(8900, &[]);
        assert_eq!(
            a,
            [
                "tunnel",
                "--no-autoupdate",
                "--loglevel",
                "info",
                "--url",
                "http://127.0.0.1:8900"
            ]
        );
        let a = tunnel_args(8901, &["*@example.com".into()]);
        assert_eq!(&a[6..], ["--allowed-mail", "*@example.com"]);
        for o in OPTIONS {
            assert!(tunnel_args(1, &["x".into()]).iter().any(|x| x == o), "{o}");
        }
        let l = Layout::new(r"C:\workbench");
        let env = tunnel_env(&l);
        assert!(env.contains(&(
            "USERPROFILE".to_string(),
            r"C:\workbench\data\cloudflared".to_string()
        )));
    }

    #[test]
    fn parses_releases_with_a_digest_only() {
        let text = r#"[
 {"tag_name":"2026.11.2","prerelease":false,"published_at":"2026-11-23T13:10:00Z","assets":[
   {"name":"cloudflared-windows-amd64.msi","browser_download_url":"https://github.com/cloudflare/cloudflared/releases/download/2026.11.2/cloudflared-windows-amd64.msi","size":1,"digest":"sha256:b74b40da283fdbb45122b32af4d00b4227c80fb222c3b5ec0634a82f712c5836"},
   {"name":"cloudflared-windows-amd64.exe","browser_download_url":"https://github.com/cloudflare/cloudflared/releases/download/2026.11.2/cloudflared-windows-amd64.exe","size":55470800,"digest":"sha256:555b46c85582461d189cac30d14ad05480d612613801be9f110b8ce08c5b2113"}]},
 {"tag_name":"2026.11.1","prerelease":false,"published_at":"2026-11-10T00:00:00Z","assets":[
   {"name":"cloudflared-windows-amd64.exe","browser_download_url":"https://github.com/cloudflare/cloudflared/releases/download/2026.11.1/cloudflared-windows-amd64.exe","size":55000000,"digest":null}]}
]"#;
        let r = parse_releases(text).unwrap();
        crate::testing::assert_package_owner(&r);
        assert_eq!(r.len(), 1, "2026.11.1 has no digest");
        assert_eq!(r[0].name, "cloudflared-2026.11.2-win-x64");
        assert_eq!(r[0].file, "2026.11.2/cloudflared-windows-amd64.exe");
        assert_eq!(r[0].size, Some(55_470_800));
        assert!(crate::install::download::check_url(&r[0].url).is_ok());
        assert!(crate::install::download::check_url(RELEASES_URL).is_ok());
        // Other repositories of Cloudflare stay out.
        assert!(
            crate::install::download::check_url(
                "https://github.com/cloudflare/workers-sdk/releases/download/x/y.exe"
            )
            .is_err()
        );
    }
}
