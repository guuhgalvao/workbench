//! Certificates: the stores of the user, the TLS policy of Windows and the
//! Authenticode signer of a program.

use super::*;

/// A certificate store of CryptoAPI, closed on drop.
pub struct CertStore(windows::Win32::Security::Cryptography::HCERTSTORE);

impl Drop for CertStore {
    fn drop(&mut self) {
        use windows::Win32::Security::Cryptography::CertCloseStore;
        // SAFETY: the handle is owned and closed once.
        unsafe {
            let _ = CertCloseStore(Some(self.0), 0);
        }
    }
}

/// The certificate in `der`, as a context (freed by the caller).
struct CertContext(*mut windows::Win32::Security::Cryptography::CERT_CONTEXT);

impl Drop for CertContext {
    fn drop(&mut self) {
        use windows::Win32::Security::Cryptography::CertFreeCertificateContext;
        if !self.0.is_null() {
            // SAFETY: a context this code created or found, freed once.
            unsafe {
                let _ = CertFreeCertificateContext(Some(self.0));
            }
        }
    }
}

fn cert_context(der: &[u8]) -> Result<CertContext> {
    use windows::Win32::Security::Cryptography::{
        CertCreateCertificateContext, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
    };
    // SAFETY: `der` outlives the call; the context is owned.
    let c = unsafe { CertCreateCertificateContext(X509_ASN_ENCODING | PKCS_7_ASN_ENCODING, der) };
    if c.is_null() {
        return Err(Error::win32(
            "CertCreateCertificateContext",
            windows::core::Error::from_thread(),
        ));
    }
    Ok(CertContext(c))
}

impl CertStore {
    /// "Trusted Root Certification Authorities" of the current user (no
    /// administrator; Windows asks the user before adding to it).
    pub fn user_root() -> Result<CertStore> {
        use windows::Win32::Security::Cryptography::{
            CERT_OPEN_STORE_FLAGS, CERT_QUERY_ENCODING_TYPE, CERT_STORE_PROV_SYSTEM_W,
            CERT_SYSTEM_STORE_CURRENT_USER, CertOpenStore,
        };
        let name = wide(std::ffi::OsStr::new("ROOT"));
        // SAFETY: `name` outlives the call; the handle is owned.
        let h = unsafe {
            CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                CERT_QUERY_ENCODING_TYPE(0),
                None,
                CERT_OPEN_STORE_FLAGS(CERT_SYSTEM_STORE_CURRENT_USER),
                Some(name.as_ptr().cast()),
            )
        }
        .map_err(|e| Error::win32("CertOpenStore", e))?;
        Ok(CertStore(h))
    }

    /// A store in memory (the tests).
    pub fn memory() -> Result<CertStore> {
        use windows::Win32::Security::Cryptography::{
            CERT_OPEN_STORE_FLAGS, CERT_QUERY_ENCODING_TYPE, CERT_STORE_PROV_MEMORY, CertOpenStore,
        };
        // SAFETY: a memory store needs no parameter; the handle is owned.
        let h = unsafe {
            CertOpenStore(
                CERT_STORE_PROV_MEMORY,
                CERT_QUERY_ENCODING_TYPE(0),
                None,
                CERT_OPEN_STORE_FLAGS(0),
                None,
            )
        }
        .map_err(|e| Error::win32("CertOpenStore", e))?;
        Ok(CertStore(h))
    }

    fn find(&self, der: &[u8]) -> Result<Option<CertContext>> {
        use windows::Win32::Security::Cryptography::{
            CERT_FIND_EXISTING, CertFindCertificateInStore, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
        };
        let c = cert_context(der)?;
        // SAFETY: the store and the context are live for the call.
        let found = unsafe {
            CertFindCertificateInStore(
                self.0,
                X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                0,
                CERT_FIND_EXISTING,
                Some(c.0 as *const c_void),
                None,
            )
        };
        Ok((!found.is_null()).then_some(CertContext(found)))
    }

    /// The certificate `der` is in the store.
    pub fn contains(&self, der: &[u8]) -> Result<bool> {
        Ok(self.find(der)?.is_some())
    }

    /// Adds `der` (for the user Root store, Windows shows its confirmation;
    /// a "No" is an error).
    pub fn add(&self, der: &[u8]) -> Result<()> {
        use windows::Win32::Security::Cryptography::{
            CERT_STORE_ADD_USE_EXISTING, CertAddEncodedCertificateToStore, X509_ASN_ENCODING,
        };
        // SAFETY: the store is live; `der` outlives the call.
        unsafe {
            CertAddEncodedCertificateToStore(
                Some(self.0),
                X509_ASN_ENCODING,
                der,
                CERT_STORE_ADD_USE_EXISTING,
                None,
            )
        }
        .map_err(|e| Error::win32("CertAddEncodedCertificateToStore", e))
    }

    /// Removes `der`. `Ok(false)` when it was not there.
    pub fn remove(&self, der: &[u8]) -> Result<bool> {
        use windows::Win32::Security::Cryptography::CertDeleteCertificateFromStore;
        let Some(mut c) = self.find(der)? else {
            return Ok(false);
        };
        let ptr = std::mem::replace(&mut c.0, std::ptr::null_mut());
        // SAFETY: the context came from the store; the call frees it.
        unsafe { CertDeleteCertificateFromStore(ptr) }
            .map_err(|e| Error::win32("CertDeleteCertificateFromStore", e))?;
        Ok(true)
    }
}

/// Checks `leaf` the way a TLS client of Windows does, with `root` as the
/// only trusted root: the chain, the dates, the server name `host`, the
/// `serverAuth` usage and the name constraints of the CA. `Err` names the
/// problem (`CERT_E_CN_NO_MATCH` and friends, as a code).
pub fn verify_tls(leaf: &[u8], root: &[u8], host: &str) -> Result<()> {
    use windows::Win32::Security::Cryptography::{
        AUTHTYPE_SERVER, CERT_CHAIN_CONTEXT, CERT_CHAIN_ENGINE_CONFIG, CERT_CHAIN_PARA,
        CERT_CHAIN_POLICY_PARA, CERT_CHAIN_POLICY_SSL, CERT_CHAIN_POLICY_STATUS,
        CertCreateCertificateChainEngine, CertFreeCertificateChain, CertFreeCertificateChainEngine,
        CertGetCertificateChain, CertVerifyCertificateChainPolicy, HCERTCHAINENGINE,
        HTTPSPolicyCallbackData, HTTPSPolicyCallbackData_0, USAGE_MATCH_TYPE_AND,
        szOID_PKIX_KP_SERVER_AUTH,
    };
    let roots = CertStore::memory()?;
    roots.add(root)?;
    let leaf = cert_context(leaf)?;
    let config = CERT_CHAIN_ENGINE_CONFIG {
        cbSize: size_of::<CERT_CHAIN_ENGINE_CONFIG>() as u32,
        hExclusiveRoot: roots.0,
        ..Default::default()
    };
    let mut engine = HCERTCHAINENGINE::default();
    // SAFETY: the config and the store are live for the call; the engine
    // is freed below.
    unsafe { CertCreateCertificateChainEngine(&config, &mut engine) }
        .map_err(|e| Error::win32("CertCreateCertificateChainEngine", e))?;
    let mut usage = [windows::core::PSTR(szOID_PKIX_KP_SERVER_AUTH.0 as *mut u8)];
    let mut para = CERT_CHAIN_PARA {
        cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
        ..Default::default()
    };
    para.RequestedUsage.dwType = USAGE_MATCH_TYPE_AND;
    para.RequestedUsage.Usage.cUsageIdentifier = 1;
    para.RequestedUsage.Usage.rgpszUsageIdentifier = usage.as_mut_ptr();
    let mut chain: *mut CERT_CHAIN_CONTEXT = std::ptr::null_mut();
    // SAFETY: every pointer is live for the call; the chain is freed below.
    let got = unsafe {
        CertGetCertificateChain(Some(engine), leaf.0, None, None, &para, 0, None, &mut chain)
    };
    let result = got
        .map_err(|e| Error::win32("CertGetCertificateChain", e))
        .and_then(|_| {
            let mut name = wide(std::ffi::OsStr::new(host));
            let mut https = HTTPSPolicyCallbackData {
                Anonymous: HTTPSPolicyCallbackData_0 {
                    cbSize: size_of::<HTTPSPolicyCallbackData>() as u32,
                },
                dwAuthType: AUTHTYPE_SERVER,
                fdwChecks: 0,
                pwszServerName: windows::core::PWSTR(name.as_mut_ptr()),
            };
            let policy = CERT_CHAIN_POLICY_PARA {
                cbSize: size_of::<CERT_CHAIN_POLICY_PARA>() as u32,
                pvExtraPolicyPara: (&mut https as *mut HTTPSPolicyCallbackData).cast(),
                ..Default::default()
            };
            let mut status = CERT_CHAIN_POLICY_STATUS {
                cbSize: size_of::<CERT_CHAIN_POLICY_STATUS>() as u32,
                ..Default::default()
            };
            // SAFETY: the chain, the parameters and the status are live.
            let ok = unsafe {
                CertVerifyCertificateChainPolicy(CERT_CHAIN_POLICY_SSL, chain, &policy, &mut status)
            };
            // SAFETY: the chain is a valid context returned above.
            let trust = unsafe { (*chain).TrustStatus.dwErrorStatus };
            if !ok.as_bool() {
                Err(Error::BadData {
                    what: host.to_string(),
                    message: "CertVerifyCertificateChainPolicy failed".into(),
                })
            } else if status.dwError != 0 || trust != 0 {
                Err(Error::BadData {
                    what: host.to_string(),
                    message: format!(
                        "TLS check failed: policy 0x{:08X}, chain 0x{trust:08X}",
                        status.dwError
                    ),
                })
            } else {
                Ok(())
            }
        });
    // SAFETY: freed once each; the chain may be null when the call failed.
    unsafe {
        if !chain.is_null() {
            CertFreeCertificateChain(chain);
        }
        CertFreeCertificateChainEngine(Some(engine));
    }
    result
}

/// The signer of an executable with a valid Authenticode signature (the
/// simple display name of the leaf certificate, `Cloudflare, Inc.`), or
/// `None` when it is not signed or the signature does not verify. No
/// network: revocation is not checked (the download is already verified by
/// its SHA-256; the signature says who built it).
pub fn authenticode_signer(exe: &Path) -> Result<Option<String>> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Security::Cryptography::{
        CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW,
    };
    use windows::Win32::Security::WinTrust::{
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_NONE, WTD_REVOKE_NONE,
        WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvCertFromChain,
        WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
    };
    if !exe.is_file() {
        return Err(Error::TargetMissing {
            path: exe.to_path_buf(),
        });
    }
    let name = wide(exe.as_os_str());
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(name.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `file`, `data` and `name` outlive both calls; the state opened
    // by the verify is always closed by the second call; the provider data,
    // signer and certificate pointers belong to that state and are read
    // before it is closed.
    unsafe {
        let status = WinVerifyTrust(
            HWND::default(),
            &mut action,
            (&mut data as *mut WINTRUST_DATA).cast(),
        );
        let mut signer = None;
        if status == 0 {
            let prov = WTHelperProvDataFromStateData(data.hWVTStateData);
            if !prov.is_null() {
                let sgnr = WTHelperGetProvSignerFromChain(prov, 0, false, 0);
                if !sgnr.is_null() {
                    let cert = WTHelperGetProvCertFromChain(sgnr, 0);
                    if !cert.is_null() && !(*cert).pCert.is_null() {
                        let mut buf = [0u16; 512];
                        let n = CertGetNameStringW(
                            (*cert).pCert,
                            CERT_NAME_SIMPLE_DISPLAY_TYPE,
                            0,
                            None,
                            Some(&mut buf),
                        ) as usize;
                        if n > 1 {
                            signer = Some(String::from_utf16_lossy(&buf[..n - 1]));
                        }
                    }
                }
            }
        }
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        let _ = WinVerifyTrust(
            HWND::default(),
            &mut action,
            (&mut data as *mut WINTRUST_DATA).cast(),
        );
        Ok(signer)
    }
}
