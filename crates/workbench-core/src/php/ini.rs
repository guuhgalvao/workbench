//! Minimal php.ini reader: enough to compare a file with the profile.

/// One `key = value` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IniEntry {
    pub key: String,
    /// Without surrounding quotes and without a trailing `; comment`.
    pub value: String,
    /// 1-based line number.
    pub line: usize,
    /// False for a commented line that looks like `;key = value`.
    pub active: bool,
}

/// A parsed php.ini.
#[derive(Debug, Clone, Default)]
pub struct Ini {
    pub entries: Vec<IniEntry>,
}

/// Parses php.ini text. Never fails: lines it does not understand are skipped.
pub fn parse(text: &str) -> Ini {
    let mut entries = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let (active, body) = match line.strip_prefix(';') {
            Some(rest) => (false, rest.trim_start()),
            None => (true, line),
        };
        let Some((k, v)) = body.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            continue;
        }
        entries.push(IniEntry {
            key: key.to_string(),
            value: parse_value(v),
            line: i + 1,
            active,
        });
    }
    Ini { entries }
}

fn parse_value(v: &str) -> String {
    let v = v.trim();
    if let Some(rest) = v.strip_prefix('"') {
        return match rest.find('"') {
            Some(end) => rest[..end].to_string(),
            None => rest.to_string(),
        };
    }
    let v = match v.find(';') {
        Some(p) => &v[..p],
        None => v,
    };
    v.trim().to_string()
}

/// `php_gd2.dll`, `gd2`, `C:/x/ext/php_gd2.dll` -> `gd2`.
pub fn extension_name(value: &str) -> String {
    let base = value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(value)
        .to_ascii_lowercase();
    let base = base.strip_suffix(".dll").unwrap_or(&base);
    base.strip_prefix("php_").unwrap_or(base).to_string()
}

impl Ini {
    /// Value of the last active line with this key (PHP uses the last one).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.active && e.key == key)
            .map(|e| e.value.as_str())
    }

    fn names(&self, key: &str) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.active && e.key == key)
            .map(|e| extension_name(&e.value))
            .collect()
    }

    /// Active `extension=` lines, as names (`gd2`, `curl`).
    pub fn extensions(&self) -> Vec<String> {
        self.names("extension")
    }

    /// Active `zend_extension=` lines, as names (`opcache`).
    pub fn zend_extensions(&self) -> Vec<String> {
        self.names("zend_extension")
    }
}

#[cfg(test)]
mod tests;
