//! SCRAM-SHA-256 verifiers for PostgreSQL (phase 12), and the passwords
//! Workbench makes.
//!
//! PostgreSQL keeps `SCRAM-SHA-256$<iterations>:<salt>$<StoredKey>:<ServerKey>`
//! (RFC 5802, RFC 7677) in `pg_authid`, and accepts that text in
//! `CREATE ROLE … PASSWORD '…'` / `ALTER ROLE … PASSWORD '…'` as is. So the
//! verifier is made here and the password itself never reaches the server,
//! its log or a statement: only its verifier does.
//!
//! HMAC (RFC 2104) and PBKDF2 (RFC 8018) are written on top of `sha2`, which
//! is already a dependency. The passwords are ASCII (SASLprep leaves them as
//! they are); a password with other characters is refused.

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::platform::winapi;

/// The iterations of PostgreSQL (`scram_iterations`, 4096 by default).
pub const ITERATIONS: u32 = 4096;
/// The salt length of PostgreSQL (`SCRAM_DEFAULT_SALT_LEN`).
pub const SALT_LEN: usize = 16;

const BLOCK: usize = 64;

/// HMAC-SHA-256.
pub fn hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let inner = Sha256::new()
        .chain_update(ipad)
        .chain_update(data)
        .finalize();
    Sha256::new()
        .chain_update(opad)
        .chain_update(inner)
        .finalize()
        .into()
}

/// PBKDF2-HMAC-SHA-256 with a 32-byte result (one block): SCRAM's `Hi()`.
pub fn pbkdf2(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut first = salt.to_vec();
    first.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac(password, &first);
    let mut out = u;
    for _ in 1..iterations {
        u = hmac(password, &u);
        for (o, x) in out.iter_mut().zip(u.iter()) {
            *o ^= x;
        }
    }
    out
}

/// Standard base64 with padding (RFC 4648); in [`crate::util`] since
/// phase 19 (the `integrity` of the npm registry uses it too).
pub use crate::util::base64;

/// The verifier of `password` with `salt` and `iterations`.
/// Only ASCII is accepted here (SASLprep would change other characters);
/// the rules of length are [`check_password`]'s, in [`verifier`].
pub fn verifier_with(password: &str, salt: &[u8], iterations: u32) -> Result<String> {
    if !password.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::BadPassword {
            message: "the password must use only letters, digits and ASCII symbols, without spaces"
                .into(),
        });
    }
    let salted = pbkdf2(password.as_bytes(), salt, iterations);
    let client_key = hmac(&salted, b"Client Key");
    let stored_key: [u8; 32] = Sha256::digest(client_key).into();
    let server_key = hmac(&salted, b"Server Key");
    Ok(format!(
        "SCRAM-SHA-256${iterations}:{}${}:{}",
        base64(salt),
        base64(&stored_key),
        base64(&server_key)
    ))
}

/// The verifier of `password`, with a new random salt.
pub fn verifier(password: &str) -> Result<String> {
    check_password(password)?;
    let salt = winapi::random_bytes(SALT_LEN)?;
    verifier_with(password, &salt, ITERATIONS)
}

/// A password Workbench accepts: 8 to 128 printable ASCII characters
/// (without the space), so SASLprep leaves it as it is and it fits a
/// `.env` without quotes.
pub fn check_password(password: &str) -> Result<()> {
    let n = password.chars().count();
    if !(8..=128).contains(&n) {
        return Err(Error::BadPassword {
            message: "the password must have 8 to 128 characters".into(),
        });
    }
    if !password.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::BadPassword {
            message: "the password must use only letters, digits and ASCII symbols, without spaces"
                .into(),
        });
    }
    Ok(())
}

/// A new password of `len` letters and digits (62 symbols, about 5.95
/// bits each: 24 characters give ~143 bits). Without symbols, it goes into
/// a `.env`, a URL or a shell without quoting.
pub fn random_password(len: usize) -> Result<String> {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut out = String::with_capacity(len);
    while out.len() < len {
        for b in winapi::random_bytes(len * 2)? {
            // 248 = 4 * 62: no bias.
            if b < 248 && out.len() < len {
                out.push(ABC[usize::from(b) % ABC.len()] as char);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn hmac_follows_rfc_4231() {
        // Test case 2.
        assert_eq!(
            hex(&hmac(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Test case 6: a key longer than the block.
        assert_eq!(
            hex(&hmac(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn pbkdf2_follows_rfc_7914() {
        // PBKDF2-HMAC-SHA256 (P="passwd", S="salt", c=1): the first 32 bytes.
        assert_eq!(
            hex(&pbkdf2(b"passwd", b"salt", 1)),
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc"
        );
    }

    #[test]
    fn the_verifier_of_rfc_7677() {
        // RFC 7677: user "user", password "pencil", salt
        // W22ZaJ0SNY7soEsUEjb6gQ==, 4096 iterations. The ServerSignature of
        // the exchange, "6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=", is
        // HMAC(ServerKey, AuthMessage): checking it checks the ServerKey.
        let salt = [
            0x5b, 0x6d, 0x99, 0x68, 0x9d, 0x12, 0x35, 0x8e, 0xec, 0xa0, 0x4b, 0x14, 0x12, 0x36,
            0xfa, 0x81,
        ];
        assert_eq!(base64(&salt), "W22ZaJ0SNY7soEsUEjb6gQ==");
        let v = verifier_with("pencil", &salt, 4096).unwrap();
        assert!(
            v.starts_with("SCRAM-SHA-256$4096:W22ZaJ0SNY7soEsUEjb6gQ==$"),
            "{v}"
        );
        let server_key_b64 = v.rsplit(':').next().unwrap();
        let salted = pbkdf2(b"pencil", &salt, 4096);
        let server_key = hmac(&salted, b"Server Key");
        assert_eq!(base64(&server_key), server_key_b64);
        let auth = "n=user,r=rOprNGfwEbeRWgbNEkqO,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096,c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0";
        assert_eq!(
            base64(&hmac(&server_key, auth.as_bytes())),
            "6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4="
        );
        // The client side of the same exchange gives the StoredKey back:
        // ClientKey = ClientProof XOR HMAC(StoredKey, AuthMessage).
        let client_key = hmac(&salted, b"Client Key");
        let stored: [u8; 32] = Sha256::digest(client_key).into();
        let sig = hmac(&stored, auth.as_bytes());
        let proof: Vec<u8> = client_key
            .iter()
            .zip(sig.iter())
            .map(|(a, b)| a ^ b)
            .collect();
        assert_eq!(
            base64(&proof),
            "dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
        );
        assert!(v.contains(&format!("${}:", base64(&stored))));
    }

    #[test]
    fn passwords_are_checked_and_made() {
        assert!(check_password("short").is_err());
        assert!(check_password("with space 123").is_err());
        assert!(check_password("acentuação123").is_err());
        assert!(check_password("Good-Pass_123!").is_ok());
        let p = random_password(24).unwrap();
        assert_eq!(p.len(), 24);
        assert!(p.bytes().all(|b| b.is_ascii_alphanumeric()));
        assert_ne!(p, random_password(24).unwrap());
        let a = verifier("Good-Pass_123!").unwrap();
        let b = verifier("Good-Pass_123!").unwrap();
        assert!(a.starts_with("SCRAM-SHA-256$4096:"));
        assert_ne!(a, b, "a new salt each time");
    }
}
