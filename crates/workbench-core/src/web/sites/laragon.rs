//! Importing the sites of Laragon (`wb site import-laragon`).

use super::*;

// ------------------------------------------------------------------ Laragon

/// What [`import_laragon`] gives.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Import {
    pub file: SitesFile,
    /// The sites found in Laragon (name, domain, root).
    pub found: Vec<(String, String, String)>,
    /// What changed in the file, and what does not come (for the user).
    pub notes: Vec<String>,
}

fn conf_value<'a>(text: &'a str, directive: &str) -> Vec<&'a str> {
    text.lines()
        .map(str::trim)
        .filter_map(|l| l.strip_prefix(directive))
        .filter(|r| r.starts_with(char::is_whitespace))
        .map(|r| r.trim().trim_end_matches(';').trim().trim_matches('"'))
        .collect()
}

/// Reads the sites of Laragon (`<from>\etc\nginx\sites-enabled`): the
/// folders of its automatic sites become a root, its extra listeners (the
/// `127.0.0.1:8000` of the Android emulator) an extra `listen` of the site
/// with the same root, and a site whose `composer.json` asks for another
/// PHP than the active one is pinned to the newest line that fits. Read
/// only; Laragon is never written.
pub fn import_laragon(from: &Path, f: &SitesFile, php: &PhpChoices) -> Result<Import> {
    let dir = from.join(r"etc\nginx\sites-enabled");
    let rd = fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))?;
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("conf"))
        })
        .collect();
    files.sort();
    let mut file = f.clone();
    let mut notes = Vec::new();
    let mut found = Vec::new();
    let mut manual = Vec::new();
    for p in &files {
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let text = fs::read_to_string(p).map_err(|e| Error::io(p, e))?;
        let roots = conf_value(&text, "root");
        let Some(root) = roots.first() else { continue };
        let root = PathBuf::from(root.replace('/', "\\"));
        if name.starts_with("00-default") {
            notes.push(format!(
                "{name}: the page of localhost and its aliases (adminer, phpmyadmin…) do not come"
            ));
            continue;
        }
        if let Some(site) = name
            .strip_prefix("auto.")
            .and_then(|n| n.strip_suffix(".conf"))
        {
            let folder = if root
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("public"))
            {
                root.parent().map(Path::to_path_buf).unwrap_or(root.clone())
            } else {
                root.clone()
            };
            let site_name = site.strip_suffix(".test").unwrap_or(site).to_string();
            found.push((site_name.clone(), site.to_string(), slashes(&root)));
            if let Some(parent) = folder.parent() {
                let r = slashes(parent);
                if !file.roots.iter().any(|x| x.eq_ignore_ascii_case(&r)) {
                    notes.push(format!("root added: {r}"));
                    file.roots.push(r);
                }
            }
            if document_root(&folder) != root {
                notes.push(format!(
                    "{site_name}: Laragon served {}, the Workbench serves {}",
                    slashes(&root),
                    slashes(&document_root(&folder))
                ));
            }
            continue;
        }
        manual.push((name, text, root));
    }
    let list = resolve(&file, php);
    for (name, text, root) in manual {
        let target = list.iter().find(|s| s.root == root);
        let listens = conf_value(&text, "listen");
        match target {
            Some(s) => {
                let default = conf_value(&text, "server_name").contains(&"_");
                for l in listens {
                    let https = l.contains(" ssl");
                    let address = l.split_whitespace().next().unwrap_or("").to_string();
                    if !valid_address(&address) {
                        notes.push(format!("{name}: listen {l} does not come (only loopback)"));
                        continue;
                    }
                    let e = file.sites.entry(s.name.clone()).or_default();
                    if !e.listen.iter().any(|x| x.address == address) {
                        e.listen.push(Listen {
                            address: address.clone(),
                            https,
                            default,
                        });
                        notes.push(format!(
                            "{}: extra listener {address} (from {name})",
                            s.name
                        ));
                    }
                }
            }
            None => notes.push(format!(
                "{name}: root {} is not a site of the Workbench: add it by hand (wb site add)",
                slashes(&root)
            )),
        }
    }
    // PHP: the active one, unless composer.json asks for another line.
    for s in resolve(&file, php) {
        let (Some(c), Some(active)) = (&s.composer_php, &php.active) else {
            continue;
        };
        if file.sites.get(&s.name).is_some_and(|e| e.php.is_some()) {
            continue;
        }
        let Some(range) = composer_range(c) else {
            continue;
        };
        let fits = |p: &SitePhp| Version::parse(&p.version).is_some_and(|v| range.test(&v));
        if fits(active) {
            continue;
        }
        match php.lines.values().rev().find(|p| fits(p)) {
            Some(p) => {
                file.sites.entry(s.name.clone()).or_default().php = Some(p.line.clone());
                notes.push(format!(
                    "{}: PHP {} (composer.json asks for {c}; the active one is {})",
                    s.name, p.line, active.version
                ));
            }
            None => notes.push(format!(
                "{}: composer.json asks for PHP {c}, and no installed version fits",
                s.name
            )),
        }
    }
    notes.push(
        "the certificate of Laragon does not come: each site gets one of the CA of the Workbench"
            .into(),
    );
    Ok(Import { file, found, notes })
}
