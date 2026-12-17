//! What can be chosen, what each thing needs, and the suggestion.

use serde::{Deserialize, Serialize};

use crate::tools::Tool;

/// One thing of the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Item {
    Php,
    Composer,
    Node,
    Pnpm,
    Yarn,
    Bun,
    Deno,
    Python,
    Uv,
    Java,
    Git,
    Sqlite,
    Nginx,
    /// "Compartilhar": `cloudflared`.
    Share,
    Mysql,
    Postgresql,
    Postgis,
    Mailpit,
}

impl Item {
    /// In the order they are installed: what is needed comes first.
    pub const ALL: [Item; 18] = [
        Item::Php,
        Item::Composer,
        Item::Node,
        Item::Pnpm,
        Item::Yarn,
        Item::Bun,
        Item::Deno,
        Item::Python,
        Item::Uv,
        Item::Java,
        Item::Git,
        Item::Sqlite,
        Item::Nginx,
        Item::Share,
        Item::Mysql,
        Item::Postgresql,
        Item::Postgis,
        Item::Mailpit,
    ];

    /// What is marked when nothing was detected.
    pub const SUGGESTED: [Item; 7] = [
        Item::Php,
        Item::Composer,
        Item::Node,
        Item::Pnpm,
        Item::Nginx,
        Item::Mysql,
        Item::Mailpit,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Item::Php => "php",
            Item::Composer => "composer",
            Item::Node => "node",
            Item::Pnpm => "pnpm",
            Item::Yarn => "yarn",
            Item::Bun => "bun",
            Item::Deno => "deno",
            Item::Python => "python",
            Item::Uv => "uv",
            Item::Java => "java",
            Item::Git => "git",
            Item::Sqlite => "sqlite",
            Item::Nginx => "nginx",
            Item::Share => "share",
            Item::Mysql => "mysql",
            Item::Postgresql => "postgresql",
            Item::Postgis => "postgis",
            Item::Mailpit => "mailpit",
        }
    }

    pub fn parse(s: &str) -> Option<Item> {
        Item::ALL.into_iter().find(|i| i.key() == s)
    }

    /// `None` for PHP (its own model) and PostGIS (inside PostgreSQL).
    pub fn tool(self) -> Option<Tool> {
        Some(match self {
            Item::Php | Item::Postgis => return None,
            Item::Composer => Tool::Composer,
            Item::Node => Tool::Node,
            Item::Pnpm => Tool::Pnpm,
            Item::Yarn => Tool::Yarn,
            Item::Bun => Tool::Bun,
            Item::Deno => Tool::Deno,
            Item::Python => Tool::Python,
            Item::Uv => Tool::Uv,
            Item::Java => Tool::Java,
            Item::Git => Tool::Git,
            Item::Sqlite => Tool::Sqlite,
            Item::Nginx => Tool::Nginx,
            Item::Share => Tool::Cloudflared,
            Item::Mysql => Tool::Mysql,
            Item::Postgresql => Tool::Postgres,
            Item::Mailpit => Tool::Mailpit,
        })
    }

    /// What it cannot work without.
    pub fn requires(self) -> Option<Item> {
        match self {
            Item::Composer => Some(Item::Php),
            Item::Yarn => Some(Item::Node),
            Item::Uv => Some(Item::Python),
            Item::Share => Some(Item::Nginx),
            Item::Postgis => Some(Item::Postgresql),
            _ => None,
        }
    }
}

/// One chosen item and the version asked (`None`: the default of the item).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub item: Item,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// An item that was marked because another one needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub item: Item,
    pub needed_by: Item,
}

/// `picks` with everything they need, in the order of [`Item::ALL`], and what
/// was added.
pub fn resolve(picks: &[Pick]) -> (Vec<Pick>, Vec<Added>) {
    let mut chosen: Vec<Pick> = Vec::new();
    for p in picks {
        if !chosen.iter().any(|c| c.item == p.item) {
            chosen.push(p.clone());
        }
    }
    let mut added = Vec::new();
    let mut i = 0;
    while i < chosen.len() {
        let item = chosen[i].item;
        if let Some(need) = item.requires()
            && !chosen.iter().any(|c| c.item == need)
        {
            chosen.push(Pick {
                item: need,
                version: None,
            });
            added.push(Added {
                item: need,
                needed_by: item,
            });
        }
        i += 1;
    }
    chosen.sort_by_key(|p| p.item);
    (chosen, added)
}

/// `php,composer,node@22`.
pub fn parse_stack(text: &str) -> Result<Vec<Pick>, String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (name, version) = match s.split_once('@') {
                Some((n, v)) if !v.is_empty() => (n, Some(v.to_string())),
                _ => (s, None),
            };
            Item::parse(name)
                .map(|item| Pick { item, version })
                .ok_or_else(|| format!("unknown item: {name}"))
        })
        .collect()
}
