//! The plan the app writes and the elevated side reads: its bytes are hashed,
//! and the SHA-256 goes on the command line.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::Step;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::winapi;

pub const PLAN_FORMAT: u32 = 1;

/// The largest plan the elevated side reads.
const MAX_PLAN: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub format: u32,
    pub root: PathBuf,
    pub steps: Vec<Step>,
}

impl Plan {
    pub fn new(layout: &Layout, steps: Vec<Step>) -> Plan {
        Plan {
            format: PLAN_FORMAT,
            root: layout.root.clone(),
            steps,
        }
    }
}

pub fn plan_sha256(bytes: &[u8]) -> String {
    crate::util::hex(&Sha256::digest(bytes))
}

/// Writes the plan to a new file of `tmp\admin` and returns it with its hash.
pub fn write_plan(layout: &Layout, plan: &Plan) -> Result<(PathBuf, String)> {
    let dir = layout.tmp_dir().join("admin");
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let bytes = serde_json::to_vec_pretty(plan).map_err(|source| Error::Json {
        path: dir.clone(),
        source,
    })?;
    let stamp = winapi::local_timestamp();
    let mut n = 1;
    loop {
        let path = dir.join(format!("{stamp}-{}-{n}.plan.json", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(&bytes).map_err(|e| Error::io(&path, e))?;
                return Ok((path, plan_sha256(&bytes)));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(Error::io(&path, e)),
        }
    }
}

/// Reads the plan **once**: the hash is checked on the bytes that are parsed.
pub fn read_plan(path: &Path, sha256: &str) -> Result<Plan> {
    let refuse = |m: &str| Error::Admin {
        message: format!("{}: {m}", path.display()),
    };
    let len = fs::metadata(path).map_err(|e| Error::io(path, e))?.len();
    if len > MAX_PLAN {
        return Err(refuse("the plan is too large"));
    }
    let bytes = fs::read(path).map_err(|e| Error::io(path, e))?;
    if !plan_sha256(&bytes).eq_ignore_ascii_case(sha256) {
        return Err(refuse(
            "the plan changed after it was approved; nothing ran",
        ));
    }
    let plan: Plan = serde_json::from_slice(&bytes).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })?;
    if plan.format != PLAN_FORMAT {
        return Err(refuse("unknown plan format"));
    }
    if plan.steps.is_empty() || plan.steps.len() > 32 {
        return Err(refuse("a plan has from 1 to 32 steps"));
    }
    Ok(plan)
}
