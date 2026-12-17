//! The log of a service, with rotation (`data\logs\<service>.log`).

use super::*;

// ------------------------------------------------------------------ log

/// `data\logs\<key>.log`, rotated.
pub struct ServiceLog {
    path: PathBuf,
    max: u64,
    keep: usize,
    trash: Arc<dyn Trash>,
    file: Option<File>,
    size: u64,
}

impl ServiceLog {
    pub fn new(dir: &Path, key: &str, policy: &Policy, trash: Arc<dyn Trash>) -> ServiceLog {
        ServiceLog {
            path: dir.join(format!("{key}.log")),
            max: policy.log_max_bytes,
            keep: policy.log_keep.max(1),
            trash,
            file: None,
            size: 0,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `<key>.<n>.log`.
    fn rotated(&self, n: usize) -> PathBuf {
        let stem = self
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.path.with_file_name(format!("{stem}.{n}.log"))
    }

    fn rotate(&mut self) -> std::io::Result<()> {
        self.file = None;
        let last = self.rotated(self.keep);
        if last.exists() {
            // Never deleted: the oldest goes to the Recycle Bin.
            if self.trash.trash(&last).is_err() {
                let stamp = winapi::local_timestamp();
                let kept = last.with_file_name(format!(
                    "{}.{stamp}",
                    last.file_name().unwrap_or_default().to_string_lossy()
                ));
                fs::rename(&last, kept)?;
            }
        }
        for n in (1..self.keep).rev() {
            let from = self.rotated(n);
            if from.exists() {
                fs::rename(&from, self.rotated(n + 1))?;
            }
        }
        if self.path.exists() {
            fs::rename(&self.path, self.rotated(1))?;
        }
        Ok(())
    }

    fn open(&mut self) -> std::io::Result<&mut File> {
        if self.file.is_none() {
            if let Some(parent) = self.path.parent() {
                fs::create_dir_all(parent)?;
            }
            let f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)?;
            self.size = f.metadata().map(|m| m.len()).unwrap_or(0);
            self.file = Some(f);
        }
        Ok(self.file.as_mut().expect("opened"))
    }

    /// Writes one line, with the local time in front.
    pub fn line(&mut self, text: &str) {
        let line = format!("{} {}\r\n", winapi::local_iso(), text.trim_end());
        let _ = (|| -> std::io::Result<()> {
            if self.size > 0 && self.size + line.len() as u64 > self.max {
                self.rotate()?;
            }
            let f = self.open()?;
            f.write_all(line.as_bytes())?;
            self.size += line.len() as u64;
            Ok(())
        })();
    }
}

/// The last `n` lines of a log file.
pub fn tail(path: &Path, n: usize) -> Vec<String> {
    let Ok(mut f) = File::open(path) else {
        return Vec::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(256 * 1024);
    let _ = std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(from));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if from > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    let skip = lines.len().saturating_sub(n);
    lines.split_off(skip)
}
