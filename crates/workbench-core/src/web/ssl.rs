//! Local HTTPS (phase 9): a CA of the Workbench and one certificate per site,
//! made with `rcgen` (ECDSA P-256), no external program.
//!
//! - **CA** "Workbench Local CA (<date>)": 10 years, `pathlen 0`, and
//!   **name constraints**: only `.test`, `.localhost` and `localhost`. Even if
//!   its key leaked, it could not sign for another domain. The certificate
//!   is in `etc\ssl\ca\workbench-ca.crt` (PEM) and `.cer` (DER); its key
//!   only in `data\secrets\ssl-ca.key.dpapi`, protected by the DPAPI of the
//!   Windows user (another PC cannot read it: it needs a new CA).
//! - **Sites:** `etc\ssl\sites\<site>.crt|.key` (+ `.json`: the names, the
//!   end date and the CA), 825 days, SAN = each domain and `*.<domain>`,
//!   `digitalSignature` and `serverAuth`. The keys of the sites stay in
//!   plain text: Nginx reads them. `_default` is the one of `localhost`.
//! - **Renewal:** a certificate is made again when it is missing, ends in
//!   less than [`RENEW_DAYS`] days, lacks a name, or is of another CA.
//! - **Trust:** the CA goes to the "Trusted Root Certification Authorities"
//!   of the **user** (Windows asks first; no administrator). Chrome, Edge
//!   and Firefox (`security.enterprise_roots.enabled`, on by default) read
//!   it. The tests use a store in memory.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose,
    GeneralSubtree, IsCa, Issuer, KeyPair, KeyUsagePurpose, NameConstraints, SanType, SerialNumber,
    date_time_ymd,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::install::download;
use crate::layout::Layout;
use crate::platform::winapi;
use crate::web::sites::Site;

/// The second key of the DPAPI blob of the CA key.
const ENTROPY: &[u8] = b"Workbench: local CA key";
/// A certificate is made again when it ends in less days than this.
pub const RENEW_DAYS: i64 = 30;
/// Days of a site certificate.
pub const SITE_DAYS: u64 = 825;
/// Years of the CA.
pub const CA_YEARS: i32 = 10;
/// The certificate of `localhost` (the default server of Nginx).
pub const DEFAULT: &str = "_default";

fn ssl_err(message: impl Into<String>) -> Error {
    Error::Service {
        name: "HTTPS".into(),
        message: message.into(),
    }
}

fn rc(e: rcgen::Error) -> Error {
    ssl_err(e.to_string())
}

// ------------------------------------------------------------------ paths

pub fn ca_crt(l: &Layout) -> PathBuf {
    l.ssl_ca_dir().join("workbench-ca.crt")
}

pub fn ca_der_path(l: &Layout) -> PathBuf {
    l.ssl_ca_dir().join("workbench-ca.cer")
}

fn ca_meta_path(l: &Layout) -> PathBuf {
    l.ssl_ca_dir().join("workbench-ca.json")
}

pub fn ca_key_path(l: &Layout) -> PathBuf {
    l.secrets_dir().join("ssl-ca.key.dpapi")
}

fn site_path(l: &Layout, name: &str, ext: &str) -> PathBuf {
    l.ssl_sites_dir().join(format!("{name}.{ext}"))
}

// ------------------------------------------------------------------ dates

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day number of [`days_from_civil`].
fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    ((y + i64::from(m <= 2)) as i32, m, d)
}

fn ymd(t: (i32, u8, u8)) -> String {
    format!("{:04}-{:02}-{:02}", t.0, t.1, t.2)
}

fn parse_ymd(s: &str) -> Option<(i32, u8, u8)> {
    let mut p = s.split('-');
    Some((
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    ))
}

/// Days from today (UTC) to `date` (`yyyy-mm-dd`); negative when past.
pub fn days_left(date: &str) -> Option<i64> {
    let (y, m, d) = parse_ymd(date)?;
    let today = winapi::utc_date();
    Some(days_from_civil(y, m, d) - days_from_civil(today.0, today.1, today.2))
}

// ------------------------------------------------------------------ the CA

/// `etc\ssl\ca\workbench-ca.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaMeta {
    /// The common name (with the date it was made).
    pub name: String,
    pub not_after: String,
    /// SHA-256 of the DER: the site certificates name it.
    pub sha256: String,
}

/// The state of the CA on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum CaState {
    Missing,
    /// Ready: its key opens on this PC.
    Ready {
        #[serde(flatten)]
        meta: CaMeta,
    },
    /// The certificate is here, the key does not open (another PC or user).
    Foreign {
        #[serde(flatten)]
        meta: CaMeta,
    },
}

fn read_meta(l: &Layout) -> Option<CaMeta> {
    let t = fs::read_to_string(ca_meta_path(l)).ok()?;
    serde_json::from_str(&t).ok()
}

fn read_ca_key(l: &Layout) -> Result<KeyPair> {
    let p = ca_key_path(l);
    let blob = fs::read(&p).map_err(|e| Error::io(&p, e))?;
    let pem = winapi::dpapi_unprotect(&blob, ENTROPY)?;
    let pem = String::from_utf8(pem).map_err(|_| ssl_err("the CA key is not text"))?;
    KeyPair::from_pem(&pem).map_err(rc)
}

/// The state of the CA.
pub fn ca_state(l: &Layout) -> CaState {
    match read_meta(l) {
        None => CaState::Missing,
        Some(meta) if !ca_der_path(l).is_file() => {
            let _ = meta;
            CaState::Missing
        }
        Some(meta) => match read_ca_key(l) {
            Ok(_) => CaState::Ready { meta },
            Err(_) => CaState::Foreign { meta },
        },
    }
}

fn ca_params(name: &str) -> CertificateParams {
    let mut p = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, name);
    dn.push(DnType::OrganizationName, "Workbench");
    p.distinguished_name = dn;
    p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    p.name_constraints = Some(NameConstraints {
        permitted_subtrees: vec![
            GeneralSubtree::DnsName("test".into()),
            GeneralSubtree::DnsName("localhost".into()),
        ],
        excluded_subtrees: Vec::new(),
    });
    p
}

fn serial(seed: &str) -> SerialNumber {
    let mut h = Sha256::new();
    h.update(seed.as_bytes());
    h.update(winapi::local_iso().as_bytes());
    h.update(std::process::id().to_le_bytes());
    let mut b = h.finalize()[..16].to_vec();
    b[0] &= 0x7f;
    SerialNumber::from_slice(&b)
}

/// What [`init`] did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaOutcome {
    pub created: bool,
    pub meta: CaMeta,
    /// The previous CA (when replaced), moved to `data\backup`.
    pub backup: Option<PathBuf>,
}

/// Makes the CA when there is none (or, with `replace`, a new one: the old
/// files go to `data\backup\<ts>-ssl-ca`). A CA whose key does not open
/// here is an error without `replace`.
pub fn init(l: &Layout, replace: bool) -> Result<CaOutcome> {
    match ca_state(l) {
        CaState::Ready { meta } if !replace => {
            return Ok(CaOutcome {
                created: false,
                meta,
                backup: None,
            });
        }
        CaState::Foreign { meta } if !replace => {
            return Err(ssl_err(format!(
                "the CA {} was made on another PC or user (its key does not open here): make a new one with wb ssl init --replace",
                meta.name
            )));
        }
        _ => {}
    }
    let mut backup = None;
    if l.ssl_ca_dir().exists() || ca_key_path(l).exists() {
        let b = l.new_backup_dir("ssl-ca");
        fs::create_dir_all(&b).map_err(|e| Error::io(&b, e))?;
        for p in [ca_crt(l), ca_der_path(l), ca_meta_path(l), ca_key_path(l)] {
            if p.is_file() {
                let to = b.join(p.file_name().expect("file"));
                fs::rename(&p, &to).map_err(|e| Error::io(&p, e))?;
            }
        }
        backup = Some(b);
    }
    let today = winapi::utc_date();
    let name = format!("Workbench Local CA ({})", ymd(today));
    let mut params = ca_params(&name);
    params.not_before = date_time_ymd(today.0, today.1, today.2);
    let end = (today.0 + CA_YEARS, today.1, today.2.min(28));
    params.not_after = date_time_ymd(end.0, end.1, end.2);
    params.serial_number = Some(serial(&name));
    let key = KeyPair::generate().map_err(rc)?;
    let cert = params.self_signed(&key).map_err(rc)?;
    let der = cert.der().to_vec();
    let meta = CaMeta {
        name,
        not_after: ymd(end),
        sha256: crate::util::hex(&Sha256::digest(&der)),
    };
    fs::create_dir_all(l.ssl_ca_dir()).map_err(|e| Error::io(l.ssl_ca_dir(), e))?;
    fs::create_dir_all(l.secrets_dir()).map_err(|e| Error::io(l.secrets_dir(), e))?;
    let blob = winapi::dpapi_protect(key.serialize_pem().as_bytes(), ENTROPY)?;
    download::write_replace(&ca_key_path(l), &blob)?;
    download::write_replace(&ca_crt(l), cert.pem().as_bytes())?;
    download::write_replace(&ca_der_path(l), &der)?;
    download::write_replace(
        &ca_meta_path(l),
        crate::util::jsonfmt::to_text(&meta)
            .expect("json")
            .as_bytes(),
    )?;
    // PHP trusts the new CA through its bundle.
    let _ = write_bundle(l);
    Ok(CaOutcome {
        created: true,
        meta,
        backup,
    })
}

fn issuer(l: &Layout) -> Result<(Issuer<'static, KeyPair>, CaMeta)> {
    let meta = read_meta(l).ok_or_else(|| ssl_err("no CA yet: wb ssl init"))?;
    let key = read_ca_key(l)?;
    Ok((Issuer::new(ca_params(&meta.name), key), meta))
}

// ------------------------------------------------------------------ sites

/// `etc\ssl\sites\<site>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CertMeta {
    pub names: Vec<String>,
    pub not_after: String,
    /// SHA-256 of the CA that signed it.
    pub ca: String,
}

/// The names of the certificate of a site: each domain and `*.<domain>`.
pub fn names_for(domains: &[String]) -> Vec<String> {
    let mut v = Vec::new();
    for d in domains {
        v.push(d.clone());
        if d != "localhost" {
            v.push(format!("*.{d}"));
        }
    }
    v
}

/// The state of the certificate of a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum CertState {
    Missing,
    Ok {
        not_after: String,
        days: i64,
    },
    Expiring {
        not_after: String,
        days: i64,
    },
    Expired {
        not_after: String,
    },
    /// Made for other names (a domain was added).
    Names {
        missing: Vec<String>,
    },
    /// Signed by another CA (the CA was replaced).
    OtherCa,
}

impl CertState {
    /// It must be made again.
    pub fn needs_issue(&self) -> bool {
        !matches!(self, CertState::Ok { .. })
    }
}

fn read_cert_meta(l: &Layout, name: &str) -> Option<CertMeta> {
    let t = fs::read_to_string(site_path(l, name, "json")).ok()?;
    serde_json::from_str(&t).ok()
}

/// The state of the certificate `name` for `domains`, against the CA `ca`.
pub fn cert_state(l: &Layout, name: &str, domains: &[String], ca: Option<&CaMeta>) -> CertState {
    let (Some(m), true, true) = (
        read_cert_meta(l, name),
        site_path(l, name, "crt").is_file(),
        site_path(l, name, "key").is_file(),
    ) else {
        return CertState::Missing;
    };
    if ca.is_some_and(|c| c.sha256 != m.ca) {
        return CertState::OtherCa;
    }
    let missing: Vec<String> = names_for(domains)
        .into_iter()
        .filter(|n| !m.names.contains(n))
        .collect();
    if !missing.is_empty() {
        return CertState::Names { missing };
    }
    match days_left(&m.not_after) {
        Some(d) if d < 0 => CertState::Expired {
            not_after: m.not_after,
        },
        Some(d) if d < RENEW_DAYS => CertState::Expiring {
            not_after: m.not_after,
            days: d,
        },
        Some(d) => CertState::Ok {
            not_after: m.not_after,
            days: d,
        },
        None => CertState::Missing,
    }
}

/// Makes the certificate `name` for `domains`.
fn issue_with(
    l: &Layout,
    issuer: &Issuer<'_, KeyPair>,
    ca: &CaMeta,
    name: &str,
    domains: &[String],
) -> Result<CertMeta> {
    let names = names_for(domains);
    let mut p = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(
        DnType::CommonName,
        domains.first().cloned().unwrap_or_default(),
    );
    dn.push(DnType::OrganizationName, "Workbench");
    p.distinguished_name = dn;
    p.subject_alt_names = names
        .iter()
        .map(|n| {
            n.clone()
                .try_into()
                .map(SanType::DnsName)
                .map_err(|_| ssl_err(format!("{n} cannot be in a certificate")))
        })
        .collect::<Result<Vec<_>>>()?;
    p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    p.use_authority_key_identifier_extension = true;
    let today = winapi::utc_date();
    p.not_before = date_time_ymd(today.0, today.1, today.2);
    let end = civil_from_days(days_from_civil(today.0, today.1, today.2) + SITE_DAYS as i64);
    p.not_after =
        date_time_ymd(today.0, today.1, today.2) + Duration::from_secs(SITE_DAYS * 86_400);
    p.serial_number = Some(serial(name));
    let key = KeyPair::generate().map_err(rc)?;
    let cert = p.signed_by(&key, issuer).map_err(rc)?;
    let meta = CertMeta {
        names,
        not_after: ymd(end),
        ca: ca.sha256.clone(),
    };
    fs::create_dir_all(l.ssl_sites_dir()).map_err(|e| Error::io(l.ssl_sites_dir(), e))?;
    download::write_replace(&site_path(l, name, "key"), key.serialize_pem().as_bytes())?;
    download::write_replace(&site_path(l, name, "crt"), cert.pem().as_bytes())?;
    download::write_replace(
        &site_path(l, name, "json"),
        crate::util::jsonfmt::to_text(&meta)
            .expect("json")
            .as_bytes(),
    )?;
    Ok(meta)
}

/// The certificate of one site, now (`wb ssl renew <site>`).
pub fn issue(l: &Layout, name: &str, domains: &[String]) -> Result<CertMeta> {
    let (iss, ca) = issuer(l)?;
    issue_with(l, &iss, &ca, name, domains)
}

/// A site with HTTPS and its certificate state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCert {
    pub name: String,
    pub domains: Vec<String>,
    #[serde(flatten)]
    pub state: CertState,
}

/// HTTPS on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub ca: CaState,
    /// The CA is in the Root store of the user (`None`: no CA).
    pub trusted: Option<bool>,
    pub sites: Vec<SiteCert>,
}

fn localhost() -> Vec<String> {
    vec!["localhost".to_string()]
}

/// The certificates the sites need: one per servable site with HTTPS,
/// and `_default` (localhost).
pub fn wanted(sites: &[Site]) -> Vec<(String, Vec<String>)> {
    let mut v: Vec<(String, Vec<String>)> = sites
        .iter()
        .filter(|s| s.servable() && s.https)
        .map(|s| (s.name.clone(), s.domains.clone()))
        .collect();
    v.push((DEFAULT.to_string(), localhost()));
    v
}

/// The state of the CA, of its trust and of every certificate.
pub fn status(l: &Layout, sites: &[Site], trust: &dyn Trust) -> Status {
    let ca = ca_state(l);
    let meta = match &ca {
        CaState::Ready { meta } | CaState::Foreign { meta } => Some(meta.clone()),
        CaState::Missing => None,
    };
    let trusted = meta.as_ref().and_then(|_| {
        fs::read(ca_der_path(l))
            .ok()
            .and_then(|der| trust.contains(&der).ok())
    });
    let sites = wanted(sites)
        .into_iter()
        .map(|(name, domains)| SiteCert {
            state: cert_state(l, &name, &domains, meta.as_ref()),
            name,
            domains,
        })
        .collect();
    Status { ca, trusted, sites }
}

/// Makes the certificates that are missing, expiring, for other names or of
/// another CA (all of them with `force`). Nothing without a ready CA.
/// Returns the names made.
pub fn ensure(l: &Layout, sites: &[Site], force: bool) -> Result<Vec<String>> {
    let CaState::Ready { .. } = ca_state(l) else {
        return Ok(Vec::new());
    };
    let (iss, ca) = issuer(l)?;
    let mut out = Vec::new();
    for (name, domains) in wanted(sites) {
        if force || cert_state(l, &name, &domains, Some(&ca)).needs_issue() {
            issue_with(l, &iss, &ca, &name, &domains)?;
            out.push(name);
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ trust

/// Where the CA is trusted: the Root store of the user, or one in memory.
pub trait Trust {
    fn contains(&self, der: &[u8]) -> Result<bool>;
    fn add(&self, der: &[u8]) -> Result<()>;
    fn remove(&self, der: &[u8]) -> Result<bool>;
}

/// "Trusted Root Certification Authorities" of the current user.
pub struct UserRoot;

impl Trust for UserRoot {
    fn contains(&self, der: &[u8]) -> Result<bool> {
        winapi::CertStore::user_root()?.contains(der)
    }
    fn add(&self, der: &[u8]) -> Result<()> {
        winapi::CertStore::user_root()?.add(der)
    }
    fn remove(&self, der: &[u8]) -> Result<bool> {
        winapi::CertStore::user_root()?.remove(der)
    }
}

impl Trust for winapi::CertStore {
    fn contains(&self, der: &[u8]) -> Result<bool> {
        winapi::CertStore::contains(self, der)
    }
    fn add(&self, der: &[u8]) -> Result<()> {
        winapi::CertStore::add(self, der)
    }
    fn remove(&self, der: &[u8]) -> Result<bool> {
        winapi::CertStore::remove(self, der)
    }
}

fn ca_der(l: &Layout) -> Result<Vec<u8>> {
    let p = ca_der_path(l);
    fs::read(&p).map_err(|e| Error::io(&p, e))
}

/// Puts the CA in `trust` (Windows asks the user for the Root store).
/// `Ok(false)`: it was already there.
pub fn trust_ca(l: &Layout, trust: &dyn Trust) -> Result<bool> {
    let der = ca_der(l)?;
    if trust.contains(&der)? {
        return Ok(false);
    }
    trust.add(&der).map_err(|e| {
        ssl_err(format!(
            "the CA was not added to the trusted roots ({e}); Windows asks before adding it: answer Yes"
        ))
    })?;
    Ok(true)
}

/// Takes the CA out of `trust`. `Ok(false)`: it was not there.
pub fn untrust_ca(l: &Layout, trust: &dyn Trust) -> Result<bool> {
    trust.remove(&ca_der(l)?)
}

// ------------------------------------------------------------------ bundle

/// The line before the CA in the bundle of PHP.
pub const BUNDLE_MARK: &str =
    "# Workbench Local CA (added by Workbench to etc/ssl/cacert.pem: this file is rewritten)";

/// The bundle of PHP against what it should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BundleState {
    /// `cacert.pem` plus the CA (or only `cacert.pem` while there is no CA).
    Ok,
    Missing,
    /// `cacert.pem` or the CA changed since it was written.
    Outdated,
    /// There is no `etc\ssl\cacert.pem` to start from.
    NoCacert,
}

/// The PEM of the CA (`etc\ssl\ca\workbench-ca.crt`), when there is one.
pub fn ca_pem(l: &Layout) -> Option<String> {
    if matches!(ca_state(l), CaState::Missing) {
        return None;
    }
    fs::read_to_string(ca_crt(l)).ok()
}

/// What `etc\ssl\cacert-workbench.pem` should hold: `cacert.pem` as it is,
/// then the CA. `None` without `cacert.pem`.
pub fn bundle_text(l: &Layout) -> Option<Vec<u8>> {
    let mut out = fs::read(l.cacert_path()).ok()?;
    if let Some(pem) = ca_pem(l) {
        if !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        out.push(b'\n');
        out.extend_from_slice(BUNDLE_MARK.as_bytes());
        out.push(b'\n');
        out.extend_from_slice(pem.replace("\r\n", "\n").trim_end().as_bytes());
        out.push(b'\n');
    }
    Some(out)
}

pub fn bundle_state(l: &Layout) -> BundleState {
    let Some(want) = bundle_text(l) else {
        return BundleState::NoCacert;
    };
    match fs::read(l.ca_bundle_path()) {
        Ok(have) if have == want => BundleState::Ok,
        Ok(_) => BundleState::Outdated,
        Err(_) => BundleState::Missing,
    }
}

/// Writes the bundle when it differs (replaced atomically). `Ok(true)`: it
/// was written. Without `cacert.pem` nothing is written.
pub fn write_bundle(l: &Layout) -> Result<bool> {
    let Some(want) = bundle_text(l) else {
        return Ok(false);
    };
    if fs::read(l.ca_bundle_path()).is_ok_and(|have| have == want) {
        return Ok(false);
    }
    download::write_replace(&l.ca_bundle_path(), &want)?;
    Ok(true)
}

#[cfg(test)]
mod tests;
