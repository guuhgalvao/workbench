use super::*;
use crate::testing::TestDir;
use crate::web::sites::{Kind, Site};

fn site(name: &str, domains: &[&str], https: bool) -> Site {
    Site {
        name: name.into(),
        kind: Kind::Auto,
        folder: PathBuf::from(r"C:\x"),
        root: PathBuf::from(r"C:\x"),
        domains: domains.iter().map(|d| d.to_string()).collect(),
        php_choice: "active".into(),
        php: None,
        https,
        client_max_body_size: None,
        listen: Vec::new(),
        composer_php: None,
        problems: Vec::new(),
    }
}

fn leaf_der(l: &Layout, name: &str) -> Vec<u8> {
    let pem = fs::read_to_string(site_path(l, name, "crt")).unwrap();
    let b64: String = pem.lines().filter(|x| !x.starts_with("-----")).collect();
    decode_b64(&b64)
}

fn decode_b64(s: &str) -> Vec<u8> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes().filter(|c| *c != b'=') {
        let v = A.iter().position(|x| *x == c).unwrap() as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    out
}

#[test]
fn dates_round_trip() {
    for d in [(1970, 1, 1), (2026, 11, 25), (2028, 2, 29), (2036, 12, 31)] {
        assert_eq!(civil_from_days(days_from_civil(d.0, d.1, d.2)), d);
    }
    assert_eq!(
        days_from_civil(2026, 11, 25) - days_from_civil(2026, 11, 1),
        24
    );
    assert!(days_left("2000-01-01").unwrap() < 0);
    assert!(days_left("2999-01-01").unwrap() > 0);
    assert!(days_left("bad").is_none());
}

#[test]
fn the_ca_signs_certificates_that_windows_accepts() {
    let t = TestDir::new("ssl-ca");
    let l = t.layout();
    assert_eq!(ca_state(&l), CaState::Missing);
    assert!(
        ensure(&l, &[], false).unwrap().is_empty(),
        "nothing without a CA"
    );

    let out = init(&l, false).unwrap();
    assert!(out.created && out.backup.is_none());
    assert!(out.meta.name.starts_with("Workbench Local CA ("));
    let key = fs::read(ca_key_path(&l)).unwrap();
    assert!(
        !String::from_utf8_lossy(&key).contains("PRIVATE KEY"),
        "the key is protected by DPAPI"
    );
    assert!(matches!(ca_state(&l), CaState::Ready { .. }));
    assert!(!init(&l, false).unwrap().created, "kept");

    let sites = vec![
        site("acme-shop", &["acme-shop.test"], true),
        site("store_exporter", &["store_exporter.test"], true),
        site("plain", &["plain.test"], false),
    ];
    let made = ensure(&l, &sites, false).unwrap();
    assert_eq!(made, ["acme-shop", "store_exporter", DEFAULT]);
    assert!(ensure(&l, &sites, false).unwrap().is_empty(), "up to date");

    let root = fs::read(ca_der_path(&l)).unwrap();
    let leaf = leaf_der(&l, "acme-shop");
    verify_ok(&leaf, &root, "acme-shop.test");
    verify_ok(&leaf, &root, "api.acme-shop.test");
    assert!(
        winapi::verify_tls(&leaf, &root, "other.test").is_err(),
        "wrong name"
    );
    verify_ok(&leaf_der(&l, DEFAULT), &root, "localhost");
    // Laragon had two sites with `_`: Windows accepts the name (Chrome is
    // checked in the real test).
    verify_ok(
        &leaf_der(&l, "store_exporter"),
        &root,
        "store_exporter.test",
    );
    // Another CA does not vouch for it.
    let t2 = TestDir::new("ssl-ca-other");
    let l2 = t2.layout();
    init(&l2, false).unwrap();
    let other = fs::read(ca_der_path(&l2)).unwrap();
    assert!(winapi::verify_tls(&leaf, &other, "acme-shop.test").is_err());

    // A domain added: the certificate is made again.
    let mut s2 = sites.clone();
    s2[0].domains.push("acme.localhost".into());
    let st = status(&l, &s2, &winapi::CertStore::memory().unwrap());
    assert_eq!(
        st.sites[0].state,
        CertState::Names {
            missing: vec!["acme.localhost".into(), "*.acme.localhost".into()]
        }
    );
    assert_eq!(st.trusted, Some(false));
    assert_eq!(ensure(&l, &s2, false).unwrap(), ["acme-shop"]);
    verify_ok(&leaf_der(&l, "acme-shop"), &root, "acme.localhost");
    verify_ok(&leaf_der(&l, "acme-shop"), &root, "tenant.acme.localhost");
    verify_ok(&leaf_der(&l, "acme-shop"), &root, "tenant.acme-shop.test");

    // A new CA: the old one goes to the backup, the sites are of another CA.
    let out = init(&l, true).unwrap();
    assert!(
        out.created
            && out
                .backup
                .as_ref()
                .unwrap()
                .join("workbench-ca.cer")
                .is_file()
    );
    let st = status(&l, &s2, &winapi::CertStore::memory().unwrap());
    assert_eq!(st.sites[0].state, CertState::OtherCa);
    assert_eq!(ensure(&l, &s2, false).unwrap().len(), 3);
}

fn verify_ok(leaf: &[u8], root: &[u8], host: &str) {
    if let Err(e) = winapi::verify_tls(leaf, root, host) {
        panic!("{host}: {e}");
    }
}

#[test]
fn the_name_constraints_limit_the_ca_to_local_domains() {
    // A certificate for a real domain, signed by the CA, is refused by the
    // TLS check: a leaked key cannot sign for the web.
    let t = TestDir::new("ssl-constraints");
    let l = t.layout();
    init(&l, false).unwrap();
    issue(&l, "evil", &["example.com".to_string()]).unwrap();
    let root = fs::read(ca_der_path(&l)).unwrap();
    let err = winapi::verify_tls(&leaf_der(&l, "evil"), &root, "example.com").unwrap_err();
    assert!(err.to_string().contains("failed"), "{err}");
}

#[test]
fn trust_goes_to_a_store_and_back() {
    let t = TestDir::new("ssl-trust");
    let l = t.layout();
    init(&l, false).unwrap();
    let store = winapi::CertStore::memory().unwrap();
    assert!(trust_ca(&l, &store).unwrap());
    assert!(!trust_ca(&l, &store).unwrap(), "already there");
    assert_eq!(status(&l, &[], &store).trusted, Some(true));
    assert!(untrust_ca(&l, &store).unwrap());
    assert!(!untrust_ca(&l, &store).unwrap());
    assert_eq!(status(&l, &[], &store).trusted, Some(false));
}

#[test]
fn a_ca_whose_key_does_not_open_is_foreign() {
    let t = TestDir::new("ssl-foreign");
    let l = t.layout();
    init(&l, false).unwrap();
    // Another PC: the DPAPI blob does not open here.
    fs::write(ca_key_path(&l), b"not a dpapi blob").unwrap();
    assert!(matches!(ca_state(&l), CaState::Foreign { .. }));
    let e = init(&l, false).unwrap_err().to_string();
    assert!(e.contains("--replace"), "{e}");
    assert!(
        ensure(&l, &[site("a", &["a.test"], true)], false)
            .unwrap()
            .is_empty()
    );
    assert!(init(&l, true).unwrap().created);
}

#[test]
fn the_bundle_of_php_is_cacert_plus_the_ca() {
    let t = TestDir::new("ssl-bundle");
    let l = t.layout();
    // Without cacert.pem nothing is written.
    assert_eq!(bundle_state(&l), BundleState::NoCacert);
    assert!(!write_bundle(&l).unwrap());
    assert!(!l.ca_bundle_path().exists());

    fs::create_dir_all(l.cacert_path().parent().unwrap()).unwrap();
    fs::write(l.cacert_path(), "## Mozilla roots\nROOT-A\n").unwrap();
    // Without a CA, the bundle is cacert.pem as it is.
    assert_eq!(bundle_state(&l), BundleState::Missing);
    assert!(write_bundle(&l).unwrap());
    assert_eq!(
        fs::read(l.ca_bundle_path()).unwrap(),
        b"## Mozilla roots\nROOT-A\n"
    );
    assert_eq!(bundle_state(&l), BundleState::Ok);
    assert!(!write_bundle(&l).unwrap(), "nothing to do");

    // A CA: the bundle is outdated until written again (`init` does it).
    init(&l, false).unwrap();
    let text = fs::read_to_string(l.ca_bundle_path()).unwrap();
    assert!(text.starts_with("## Mozilla roots\nROOT-A\n\n"));
    assert!(text.contains(BUNDLE_MARK));
    let pem = ca_pem(&l).unwrap().replace("\r\n", "\n");
    assert!(text.ends_with(&format!("{}\n", pem.trim_end())));
    assert_eq!(bundle_state(&l), BundleState::Ok);
    // The cacert.pem untouched.
    assert_eq!(
        fs::read(l.cacert_path()).unwrap(),
        b"## Mozilla roots\nROOT-A\n"
    );

    // cacert.pem updated: outdated, then written again with the CA.
    fs::write(l.cacert_path(), "ROOT-B").unwrap();
    assert_eq!(bundle_state(&l), BundleState::Outdated);
    assert!(write_bundle(&l).unwrap());
    let text = fs::read_to_string(l.ca_bundle_path()).unwrap();
    assert!(text.starts_with("ROOT-B\n\n"));
    assert!(text.contains("BEGIN CERTIFICATE"));
}
