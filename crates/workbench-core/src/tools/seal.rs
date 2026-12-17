//! The seal of a native program (Bun, Deno; phase 19): its SHA-256 written
//! into the version folder when it was installed, so the Diagnostic can tell
//! that `bun upgrade` or `deno upgrade` replaced it later. The zip hash in
//! the manifest says nothing about the `.exe`.

use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::install::download::sha256_file;

/// The file in the version folder.
pub const SEAL_FILE: &str = "workbench-exe.sha256";

/// What the seal says about the program of a version folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sealed {
    /// No seal (a version made another way), or no program.
    Unknown,
    Ok,
    Modified {
        found: String,
        expected: String,
    },
}

/// Writes the seal of `dir\<exe>` (once, on install).
pub fn write(dir: &Path, exe: &str) -> Result<()> {
    let sha = sha256_file(&dir.join(exe))?;
    let p = dir.join(SEAL_FILE);
    fs::write(&p, format!("{sha}\n")).map_err(|e| Error::io(&p, e))
}

/// Compares `dir\<exe>` with its seal (reads the program once).
pub fn verify(dir: &Path, exe: &str) -> Sealed {
    let Ok(text) = fs::read_to_string(dir.join(SEAL_FILE)) else {
        return Sealed::Unknown;
    };
    let expected = text.trim().to_ascii_lowercase();
    let Ok(found) = sha256_file(&dir.join(exe)) else {
        return Sealed::Unknown;
    };
    if found == expected {
        Sealed::Ok
    } else {
        Sealed::Modified { found, expected }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    #[test]
    fn a_replaced_program_is_told_from_its_seal() {
        let t = TestDir::new("seal");
        let d = t.path.join("v");
        fs::create_dir_all(&d).unwrap();
        assert_eq!(verify(&d, "x.exe"), Sealed::Unknown);
        fs::write(d.join("x.exe"), "one").unwrap();
        assert_eq!(verify(&d, "x.exe"), Sealed::Unknown, "no seal yet");
        write(&d, "x.exe").unwrap();
        assert_eq!(verify(&d, "x.exe"), Sealed::Ok);
        fs::write(d.join("x.exe"), "two").unwrap();
        assert!(matches!(verify(&d, "x.exe"), Sealed::Modified { .. }));
    }
}
