use super::*;
use crate::testing::TestDir;
use crate::web::sites::{Kind, Listen, SitePhp};

fn site(name: &str, folder: &Path) -> Site {
    Site {
        name: name.into(),
        kind: Kind::Auto,
        folder: folder.to_path_buf(),
        root: folder.join("public"),
        domains: vec![format!("{name}.test")],
        php_choice: "active".into(),
        php: None,
        https: true,
        client_max_body_size: None,
        listen: Vec::new(),
        composer_php: None,
        problems: Vec::new(),
    }
}

#[test]
fn the_shares_live_in_tmp_and_are_cleared() {
    let t = TestDir::new("share-file");
    let l = t.layout();
    assert!(load(&l).is_empty());
    let s = Share {
        site: "blog".into(),
        port: 47900,
        allowed_mail: vec!["*@example.com".into()],
        since: "2026-12-01T10:00:00".into(),
    };
    save(&l, std::slice::from_ref(&s)).unwrap();
    assert_eq!(l.shares_file(), l.root.join(r"tmp\nginx\shares.json"));
    assert_eq!(load(&l), [s]);
    assert_eq!(ports(&l).get("blog"), Some(&47900));
    assert_eq!(key("blog"), "share-blog");
    assert_eq!(site_of("share-blog"), Some("blog"));
    assert_eq!(site_of("php-8.4"), None);
    // The tunnel is a service while the site is shared.
    assert!(crate::services::keys(&l).contains(&"share-blog".to_string()));
    clear(&l).unwrap();
    assert!(!l.shares_file().exists());
    assert!(load(&l).is_empty());
    clear(&l).unwrap();
    assert!(!crate::services::keys(&l).contains(&"share-blog".to_string()));
}

#[test]
fn the_port_skips_what_is_taken_and_what_listens() {
    let t = TestDir::new("share-port");
    // A process listening on the first port of the range.
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = busy.local_addr().unwrap().port();
    let web = Web {
        share_port_base: base,
        php_port_base: base - 84 + 2, // PHP 8.4 -> base + 2
        ..Web::default()
    };
    let mut a = site("a", &t.path.join("a"));
    a.php = Some(SitePhp {
        name: "php-8.4.28-nts-Win32-vs17-x64".into(),
        version: "8.4.28".into(),
        line: "8.4".into(),
        major: 8,
        minor: 4,
        dir: t.path.join("php"),
    });
    a.listen = vec![Listen {
        address: format!("127.0.0.1:{}", base + 3),
        https: false,
        default: false,
    }];
    let shares = vec![Share {
        site: "b".into(),
        port: base + 1,
        allowed_mail: Vec::new(),
        since: String::new(),
    }];
    let p = pick_port(&web, &shares, &[a]).unwrap();
    assert!(p >= base + 4, "{p} (base {base})");
    drop(busy);
}

#[test]
fn warnings_read_the_project_without_values() {
    let t = TestDir::new("share-warn");
    let dir = t.path.join("app");
    fs::create_dir_all(dir.join(r"public")).unwrap();
    fs::create_dir_all(dir.join(r"app\Providers")).unwrap();
    let s = site("app", &dir);
    assert!(warnings(&s).is_empty());
    fs::write(dir.join(".env"), "APP_NAME=x\nAPP_DEBUG=\"true\"\n").unwrap();
    fs::write(
        dir.join(r"app\Providers\AppServiceProvider.php"),
        "<?php URL::forceRootUrl(config('app.url'));",
    )
    .unwrap();
    fs::write(dir.join(r"public\hot"), "http://[::1]:5173").unwrap();
    assert_eq!(
        warnings(&s),
        [Warning::AppDebug, Warning::RootUrl, Warning::ViteHot]
    );
    fs::write(dir.join(".env"), "APP_DEBUG=false\n").unwrap();
    assert!(!warnings(&s).contains(&Warning::AppDebug));
    assert_eq!(
        env_value("A=1\n APP_URL = 'https://x' \n", "APP_URL"),
        Some("https://x")
    );

    // WordPress: a fixed address warns; one built from the host does not.
    let wp = t.path.join("wp");
    fs::create_dir_all(&wp).unwrap();
    let mut s = site("wp", &wp);
    s.root = wp.clone();
    fs::write(wp.join("wp-config.php"), "<?php define('DB_NAME','x');").unwrap();
    assert_eq!(warnings(&s), [Warning::WordpressHome]);
    fs::write(
        wp.join("wp-config.php"),
        "<?php define('WP_HOME', 'https://' . $_SERVER['HTTP_HOST']);",
    )
    .unwrap();
    assert!(warnings(&s).is_empty());
}

#[test]
fn the_tunnel_service_runs_cloudflared_from_data() {
    let t = TestDir::new("share-def");
    let l = t.layout();
    let s = Share {
        site: "blog".into(),
        port: 47900,
        allowed_mail: Vec::new(),
        since: String::new(),
    };
    // Not installed: a clear error.
    let e = def(&l, &s).unwrap_err();
    assert!(e.to_string().contains("not installed"), "{e}");
    let dir = l
        .root
        .join(r"bin\cloudflared\cloudflared-2026.11.2-win-x64");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("cloudflared.exe"), "cloudflared 2026.11.2").unwrap();
    let d = def(&l, &s).unwrap();
    assert_eq!(d.key, "share-blog");
    assert_eq!(d.exe, dir.join("cloudflared.exe"));
    assert!(d.args.contains(&"http://127.0.0.1:47900".to_string()));
    assert!(!d.restart);
    assert!(d.watch.is_some());
    assert_eq!(d.cwd.as_deref(), Some(l.cloudflared_home().as_path()));
    assert!(l.cloudflared_home().is_dir());
}

#[test]
fn the_known_problems_of_cloudflared_are_said_plainly() {
    let line = r#"ERR failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": 429 Too Many Requests"#;
    let code = cloudflared::known_problem(line).unwrap();
    assert!(problem_text(code).contains("try again"), "{code}");
    assert_eq!(problem_text("other"), "see the log of the tunnel");
}
