//! MD5, random bytes and DPAPI.

use super::*;

// ------------------------------------------------------------------ md5

/// MD5 by the Windows CNG (`BCryptHash`), for the checksum MySQL publishes.
/// Only used to compare with a published value, never as a security hash
/// on its own (the SHA-256 goes to the manifest too).
pub struct Md5 {
    handle: windows::Win32::Security::Cryptography::BCRYPT_HASH_HANDLE,
}

impl Md5 {
    pub fn new() -> Result<Md5> {
        use windows::Win32::Security::Cryptography::{
            BCRYPT_HASH_HANDLE, BCRYPT_MD5_ALG_HANDLE, BCryptCreateHash,
        };
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // SAFETY: the pseudo-handle of MD5 needs no provider; CNG allocates
        // the hash object when no buffer is given.
        let status = unsafe { BCryptCreateHash(BCRYPT_MD5_ALG_HANDLE, &mut handle, None, None, 0) };
        status
            .ok()
            .map_err(|e| Error::win32("BCryptCreateHash", e))?;
        Ok(Md5 { handle })
    }

    pub fn update(&mut self, data: &[u8]) -> Result<()> {
        use windows::Win32::Security::Cryptography::BCryptHashData;
        // SAFETY: `handle` is a live hash; `data` outlives the call.
        unsafe { BCryptHashData(self.handle, data, 0) }
            .ok()
            .map_err(|e| Error::win32("BCryptHashData", e))
    }

    /// Lowercase hex.
    pub fn finish(self) -> Result<String> {
        use windows::Win32::Security::Cryptography::BCryptFinishHash;
        let mut out = [0u8; 16];
        // SAFETY: `handle` is a live hash; MD5 is 16 bytes.
        unsafe { BCryptFinishHash(self.handle, &mut out, 0) }
            .ok()
            .map_err(|e| Error::win32("BCryptFinishHash", e))?;
        Ok(crate::util::hex(&out))
    }
}

impl Drop for Md5 {
    fn drop(&mut self) {
        use windows::Win32::Security::Cryptography::BCryptDestroyHash;
        // SAFETY: destroyed once; `finish` leaves the handle valid.
        unsafe {
            let _ = BCryptDestroyHash(self.handle);
        }
    }
}

// ------------------------------------------------------------------ dpapi

fn blob(data: &[u8]) -> windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB {
    windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    }
}

/// Takes the bytes of a blob CryptoAPI allocated, then frees it.
fn take(out: windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> Vec<u8> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: CryptoAPI returned `cbData` bytes at `pbData`, freed once with
    // LocalFree after the copy.
    unsafe {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        v
    }
}

/// `n` random bytes from the system generator (`BCryptGenRandom`): the
/// salts of SCRAM and the passwords Workbench makes.
pub fn random_bytes(n: usize) -> Result<Vec<u8>> {
    use windows::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    let mut buf = vec![0u8; n];
    // SAFETY: `buf` is a live, writable slice for the call.
    unsafe { BCryptGenRandom(None, &mut buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .map_err(|e| Error::win32("BCryptGenRandom", e))?;
    Ok(buf)
}

/// Protects `data` with the DPAPI of the current user (only this user, on
/// this PC, can read it back), with `entropy` as a second key.
pub fn dpapi_protect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    let input = blob(data);
    let extra = blob(entropy);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input blobs point to live slices; CryptoAPI allocates `out`.
    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            Some(&extra),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    }
    .map_err(|e| Error::win32("CryptProtectData", e))?;
    Ok(take(out))
}

/// Reads back what [`dpapi_protect`] wrote.
pub fn dpapi_unprotect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    let input = blob(data);
    let extra = blob(entropy);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in dpapi_protect.
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&extra),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    }
    .map_err(|e| Error::win32("CryptUnprotectData", e))?;
    Ok(take(out))
}
