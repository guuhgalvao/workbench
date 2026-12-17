//! SHA-256, SHA3-256, SHA-512 and MD5 of files.

use super::*;

// ------------------------------------------------------------------ hashing

/// Lowercase hex SHA-256 of a file.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// The SHA-512 of a file in standard base64, as the `integrity` of the npm
/// registry writes it after `sha512-` (phase 19).
pub fn sha512_base64_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut h = sha2::Sha512::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(crate::util::base64(&h.finalize()))
}

/// Lowercase hex SHA3-256 of a file, as the SQLite download page writes it
/// (phase 21).
pub fn sha3_256_file(path: &Path) -> Result<String> {
    use sha3::Digest as _;
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut h = sha3::Sha3_256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// True for 64 hex digits.
pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// True for 32 hex digits.
pub fn is_md5(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Lowercase hex SHA-256 of a file and, when asked, its MD5 (one read).
pub fn hash_file(path: &Path, with_md5: bool) -> Result<(String, Option<String>)> {
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut h = Sha256::new();
    let mut md5 = if with_md5 {
        Some(winapi::Md5::new()?)
    } else {
        None
    };
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        if let Some(m) = md5.as_mut() {
            m.update(&buf[..n])?;
        }
    }
    let md5 = match md5 {
        Some(m) => Some(m.finish()?),
        None => None,
    };
    Ok((hex(&h.finalize()), md5))
}
