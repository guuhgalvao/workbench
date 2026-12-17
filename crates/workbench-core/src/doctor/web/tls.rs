//! HTTPS: the local CA, its trust, the certificates of the sites and the CA
//! in PHP and Node.

use super::*;

/// The CA outside the browsers (phase 10): the bundle of PHP and
/// `NODE_EXTRA_CA_CERTS`. Only when the CA exists.
pub(super) fn check_ca_outside(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    let points_to_bundle = |v: &str| {
        v.replace('\\', "/")
            .ends_with("/etc/ssl/cacert-workbench.pem")
    };
    let profile = crate::php::profile::load(&l.profile_path()).ok();
    let keys = ["curl.cainfo", "openssl.cafile"];
    let uses_bundle = profile.as_ref().is_some_and(|p| {
        keys.iter().any(|k| {
            p.paths
                .get(k)
                .or_else(|| p.settings.get(k))
                .is_some_and(points_to_bundle)
        })
    });
    let bundle = l.ca_bundle_path().display().to_string();
    match ssl::bundle_state(l) {
        ssl::BundleState::Missing | ssl::BundleState::NoCacert if uses_bundle => out.push(
            Finding::new(
                "php-ca-bundle-missing",
                Severity::Error,
                "the PHP profile points to the bundle of the Workbench, which does not exist: HTTPS from PHP fails",
            )
            .subject(bundle.clone())
            .hint("run: wb ssl bundle --apply (it needs etc\\ssl\\cacert.pem)"),
        ),
        ssl::BundleState::Outdated => out.push(
            Finding::new(
                "php-ca-bundle-outdated",
                Severity::Warning,
                "the bundle of PHP is behind cacert.pem or the CA",
            )
            .subject(bundle.clone())
            .hint("run: wb ssl bundle --apply"),
        ),
        _ => {}
    }
    let Some(_) = ssl::ca_pem(l) else {
        return;
    };
    if let Some(p) = &profile {
        let old: Vec<&str> = keys
            .iter()
            .copied()
            .filter(|k| {
                p.paths
                    .get(k)
                    .or_else(|| p.settings.get(k))
                    .is_some_and(|v| !points_to_bundle(v))
            })
            .collect();
        if !old.is_empty() {
            out.push(
                Finding::new(
                    "php-ca-profile-old",
                    Severity::Info,
                    format!(
                        "{} of the PHP profile do not use the bundle with the CA: PHP does not trust the sites over HTTPS",
                        old.join(" and ")
                    ),
                )
                .subject(old.join(", "))
                .hint("run: wb ssl bundle --apply, then wb php profile ca-bundle on --all (shows the diff of every php.ini; --apply writes, with backups)"),
            );
        }
    }
    let want = ssl::ca_crt(l).display().to_string();
    match crate::platform::env::read(&e.user, crate::integration::NODE_EXTRA_CA_CERTS) {
        Ok(None) => out.push(
            Finding::new(
                "node-ca-env-missing",
                Severity::Warning,
                format!("NODE_EXTRA_CA_CERTS is not set: Node does not trust the sites over HTTPS (expected {want})"),
            )
            .subject(crate::integration::NODE_EXTRA_CA_CERTS)
            .fixes(&[Fix::Integrate]),
        ),
        Ok(Some(v)) if pathvar::normalize(&v.raw) != pathvar::normalize(&want) => out.push(
            Finding::new(
                "node-ca-env-other",
                Severity::Info,
                format!("NODE_EXTRA_CA_CERTS is {} (the CA of the Workbench is {want})", v.raw),
            )
            .subject(crate::integration::NODE_EXTRA_CA_CERTS)
            .hint("run: wb integrate --replace NODE_EXTRA_CA_CERTS --apply"),
        ),
        _ => {}
    }
}

pub(super) fn check_ssl(l: &Layout, list: &[Site], out: &mut Vec<Finding>) {
    if !list.iter().any(|s| s.servable() && s.https) {
        return;
    }
    match ssl::ca_state(l) {
        CaState::Missing => {
            out.push(
                Finding::new(
                    "ssl-ca-missing",
                    Severity::Warning,
                    "no local CA yet: the sites are served on HTTP only",
                )
                .hint("run: wb ssl init --apply"),
            );
            return;
        }
        CaState::Foreign { meta } => {
            out.push(
                Finding::new(
                    "ssl-ca-foreign",
                    Severity::Warning,
                    format!(
                        "the CA {} was made on another PC or user (its key does not open here)",
                        meta.name
                    ),
                )
                .subject(meta.name)
                .hint("run: wb ssl init --replace --apply"),
            );
            return;
        }
        CaState::Ready { meta } => {
            if is_real_root(l)
                && let Ok(der) = fs::read(ssl::ca_der_path(l))
                && !ssl::Trust::contains(&ssl::UserRoot, &der).unwrap_or(true)
            {
                out.push(
                    Finding::new(
                        "ssl-ca-not-trusted",
                        Severity::Warning,
                        format!(
                            "Windows does not trust the CA {} yet: the browsers warn",
                            meta.name
                        ),
                    )
                    .subject(meta.name.clone())
                    .hint("run: wb ssl trust --apply (Windows asks first)"),
                );
            }
            if let Some(d) = ssl::days_left(&meta.not_after)
                && d < 90
            {
                out.push(
                    Finding::new(
                        "ssl-ca-expiring",
                        Severity::Warning,
                        format!("the CA ends on {} ({d} days)", meta.not_after),
                    )
                    .hint("run: wb ssl init --replace --apply"),
                );
            }
        }
    }
    let st = ssl::status(l, list, &NoTrust);
    for c in st.sites {
        let (code, sev, msg) = match &c.state {
            CertState::Ok { .. } => continue,
            CertState::Missing => (
                "ssl-cert-missing",
                Severity::Info,
                format!(
                    "{}: no certificate yet (made when the configuration is applied)",
                    c.name
                ),
            ),
            CertState::Expiring { not_after, days } => (
                "ssl-cert-expiring",
                Severity::Info,
                format!(
                    "{}: the certificate ends on {not_after} ({days} days)",
                    c.name
                ),
            ),
            CertState::Expired { not_after } => (
                "ssl-cert-expired",
                Severity::Warning,
                format!("{}: the certificate ended on {not_after}", c.name),
            ),
            CertState::Names { missing } => (
                "ssl-cert-names",
                Severity::Info,
                format!("{}: the certificate lacks {}", c.name, missing.join(", ")),
            ),
            CertState::OtherCa => (
                "ssl-cert-other-ca",
                Severity::Warning,
                format!("{}: the certificate is of another CA", c.name),
            ),
        };
        out.push(
            Finding::new(code, sev, msg)
                .subject(c.name.clone())
                .hint("run: wb ssl renew --apply"),
        );
    }
}

/// The trust is read apart (only for the real root).
struct NoTrust;

impl ssl::Trust for NoTrust {
    fn contains(&self, _: &[u8]) -> crate::Result<bool> {
        Ok(false)
    }
    fn add(&self, _: &[u8]) -> crate::Result<()> {
        Ok(())
    }
    fn remove(&self, _: &[u8]) -> crate::Result<bool> {
        Ok(false)
    }
}
