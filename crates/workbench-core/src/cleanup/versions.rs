//! The installed versions nothing uses: not active, not the PHP of a site,
//! not the Node a project asks for. Only suggestions: they are removed by
//! the screens (and `wb <tool> remove`) of each version, to the Recycle Bin.

use std::path::{Path, PathBuf};

use super::{Category, Ctx, Item, Note, Removal, Target};
use crate::tools::{self, Tool};
use crate::{php, php::discovery, projects::node_project, web::sites};

fn suggestion(kind: &str, dir: &Path, name: &str) -> Item {
    let mut i = Item::new(
        Category::Versions,
        kind,
        dir,
        name.to_string(),
        Target::Whole,
        Removal::Suggestion,
    );
    i.marked = false;
    i.version = Some(name.to_string());
    i
}

pub(crate) fn scan(ctx: &Ctx, projects: &[PathBuf], out: &mut Vec<Item>) {
    let l = ctx.layout;
    let sites = sites::list(l).unwrap_or_default();

    if let Ok(found) = discovery::discover(l) {
        let active = php::active(l, &found)
            .ok()
            .and_then(|a| a.install().map(|i| i.name.clone()));
        for i in &found.installs {
            if active.as_deref() == Some(i.name.as_str()) {
                continue;
            }
            let users: Vec<&str> = sites
                .iter()
                .filter(|s| s.php.as_ref().is_some_and(|p| p.name == i.name))
                .map(|s| s.name.as_str())
                .collect();
            if users.is_empty() {
                out.push(suggestion("php-version", &i.dir, &i.name));
            }
        }
    }

    for t in Tool::ALL {
        let Ok(found) = tools::discover(l, t) else {
            continue;
        };
        let active = tools::active(l, &found)
            .ok()
            .and_then(|a| a.install().map(|i| i.name.clone()));
        let mut wanted: Vec<(String, String)> = Vec::new();
        if t == Tool::Node {
            for p in projects {
                if let Some(spec) = node_project::detect(p)
                    && let Some(i) = node_project::resolve(spec, &found, None).installed
                {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    wanted.push((i.name, name));
                }
            }
        }
        for i in &found.installs {
            if active.as_deref() == Some(i.name.as_str()) {
                continue;
            }
            let mut item = suggestion(&format!("{}-version", t.key()), &i.dir, &i.name);
            let by: Vec<&str> = wanted
                .iter()
                .filter(|(n, _)| *n == i.name)
                .map(|(_, p)| p.as_str())
                .collect();
            if !by.is_empty() {
                // Asked for by a project: listed, with who asks.
                item.note = Some(Note::new("wanted-by", &by.join(", ")));
            }
            out.push(item);
        }
    }
}
