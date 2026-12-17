//! What is left of things that no longer exist: the certificates of
//! `etc\ssl\sites` of sites that were removed (decision 6 of phase 11: to
//! the Recycle Bin, not marked). Only the `<name>.crt|.key|.json` of a name
//! that is not a site nor `_default`; and, since phase 18, the `*-old.phar`
//! of a Composer `self-update` in `data\composer`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::walk::{self, is_link};
use super::{Category, Ctx, Item, Removal, Target};
use crate::web::sites;

pub(crate) fn scan(ctx: &Ctx, out: &mut Vec<Item>) {
    composer_old_phars(ctx, out);
    let l = ctx.layout;
    let dir = l.ssl_sites_dir();
    let Ok(list) = sites::list(l) else {
        // Without the list of sites nothing can be called a leftover.
        return;
    };
    let names: Vec<String> = list.iter().map(|s| s.name.to_lowercase()).collect();
    let mut by_name: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for (p, m) in walk::children(&dir) {
        if m.is_dir() || is_link(&m) {
            continue;
        }
        let file = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let Some((stem, ext)) = file.rsplit_once('.') else {
            continue;
        };
        if !matches!(ext, "crt" | "key" | "json") || stem == "_default" {
            continue;
        }
        if !names.iter().any(|n| n == stem) {
            by_name.entry(stem.to_string()).or_default().push(p);
        }
    }
    for (name, paths) in by_name {
        let mut i = Item::new(
            Category::Leftovers,
            "ssl-site",
            &dir.join(format!("{name}.crt")),
            format!("etc\\ssl\\sites\\{name}.*"),
            Target::Entries { paths },
            Removal::Trash,
        );
        i.marked = false;
        out.push(i);
    }
}

/// The `*-old.phar` that `composer self-update` leaves in `COMPOSER_HOME`
/// (phase 18): to the Recycle Bin, not marked. Workbench never runs the
/// `self-update`; these are from before it managed the versions.
fn composer_old_phars(ctx: &Ctx, out: &mut Vec<Item>) {
    let dir = ctx.layout.composer_home();
    let paths: Vec<PathBuf> = walk::children(&dir)
        .into_iter()
        .filter(|(p, m)| {
            !m.is_dir()
                && !is_link(m)
                && p.file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .is_some_and(|n| n.ends_with("-old.phar"))
        })
        .map(|(p, _)| p)
        .collect();
    if paths.is_empty() {
        return;
    }
    let mut i = Item::new(
        Category::Leftovers,
        "composer-old-phar",
        &dir,
        "data\\composer\\*-old.phar".into(),
        Target::Entries { paths },
        Removal::Trash,
    );
    i.marked = false;
    out.push(i);
}
