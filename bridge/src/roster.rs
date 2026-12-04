// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The roster: `agents/<slug>/README.md` frontmatter, read at run time.
//!
//! The reader keeps to the subset `hack/lib-frontmatter.sh` reads (one scalar
//! or one list per key, no nesting) and to its rules, so the bridge and the
//! shell tooling see the same values: the frontmatter is the block between the
//! first two `---` lines; a scalar is `key: value` with surrounding quotes
//! stripped; a list is the `- item` lines after `key:`, ended by the next line
//! that starts with a letter.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use crate::error::Error;

/// Tier of a deity that does not declare one.
pub const DEFAULT_TIER: &str = "specialist";
/// Tier of Zeus, the sole orchestrator (ADR-0001).
pub const ORCHESTRATOR: &str = "orchestrator";

/// One deity, as the bridge needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deity {
    /// Directory name under `agents/`, the roster slug.
    pub slug: String,
    /// Display name (`name:`).
    pub name: String,
    /// `tier:`, `specialist` when unset.
    pub tier: String,
    /// `harness:`, unset when the deity inherits its caller's harness.
    pub harness: Option<String>,
    /// `model:`, a model tier.
    pub model: Option<String>,
    /// `handoffs:`, the slugs this deity may delegate to.
    pub handoffs: Vec<String>,
    /// `capabilities:`; only a deity with `delegate` may delegate.
    pub capabilities: Vec<String>,
}

/// Every deity of an agentheon checkout, by slug.
#[derive(Debug, Clone, Default)]
pub struct Roster {
    deities: BTreeMap<String, Deity>,
}

impl Roster {
    /// Read every `agents/<slug>/README.md` under `root`.
    pub fn load(root: &Path) -> Result<Self, Error> {
        let agents = root.join("agents");
        let entries =
            std::fs::read_dir(&agents).map_err(|source| Error::io("list", &agents, source))?;
        let mut deities = BTreeMap::new();
        for entry in entries {
            let entry = entry.map_err(|source| Error::io("list", &agents, source))?;
            let slug = entry.file_name().to_string_lossy().into_owned();
            let readme = entry.path().join("README.md");
            if !is_slug(&slug) || !readme.is_file() {
                continue;
            }
            let text = std::fs::read_to_string(&readme)
                .map_err(|source| Error::io("read", &readme, source))?;
            let deity = Deity::from_frontmatter(&slug, &text);
            if deity.name.to_lowercase() != slug {
                tracing::warn!(%slug, name = %deity.name, "name does not match its directory; skipped");
                continue;
            }
            deities.insert(slug, deity);
        }
        if deities.is_empty() {
            return Err(Error::EmptyRoster(agents));
        }
        Ok(Self { deities })
    }

    /// Build a roster from deities (tests).
    pub fn from_deities(deities: impl IntoIterator<Item = Deity>) -> Self {
        Self {
            deities: deities.into_iter().map(|d| (d.slug.clone(), d)).collect(),
        }
    }

    /// The deity of a roster slug.
    pub fn get(&self, slug: &str) -> Option<&Deity> {
        self.deities.get(slug)
    }

    /// Every deity reachable from `slug` through `handoffs`, transitively,
    /// `slug` itself left out: the set `closure` in `hack/gen-plugin.sh`
    /// renders as Zeus's Claude Code allowlist. A specialist's `handoffs`
    /// (its next hops) are followed too; a handoff that is not a roster slug
    /// is skipped, and a cycle ends the walk.
    pub fn reachable(&self, slug: &str) -> BTreeSet<&str> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([slug]);
        while let Some(current) = queue.pop_front() {
            let Some(deity) = self.deities.get(current) else {
                continue;
            };
            for next in &deity.handoffs {
                let Some((known, _)) = self.deities.get_key_value(next.as_str()) else {
                    continue;
                };
                if known != slug && seen.insert(known.as_str()) {
                    queue.push_back(known.as_str());
                }
            }
        }
        seen
    }

    /// Number of deities.
    pub fn len(&self) -> usize {
        self.deities.len()
    }

    /// Whether the roster is empty.
    pub fn is_empty(&self) -> bool {
        self.deities.is_empty()
    }
}

impl Deity {
    /// Whether the deity is the orchestrator (`tier: orchestrator`).
    pub fn is_orchestrator(&self) -> bool {
        self.tier == ORCHESTRATOR
    }

    /// Read the fields the bridge needs from a README's frontmatter.
    pub fn from_frontmatter(slug: &str, text: &str) -> Self {
        let block = frontmatter(text);
        let tier = scalar(&block, "tier").unwrap_or_default();
        Self {
            slug: slug.to_owned(),
            name: scalar(&block, "name").unwrap_or_default(),
            tier: if tier.is_empty() {
                DEFAULT_TIER.to_owned()
            } else {
                tier
            },
            harness: scalar(&block, "harness").filter(|h| !h.is_empty()),
            model: scalar(&block, "model").filter(|m| !m.is_empty()),
            handoffs: list(&block, "handoffs"),
            capabilities: list(&block, "capabilities"),
        }
    }
}

/// A roster slug: lowercase ASCII letters, digits and `-`, as directories are
/// named. Slugs also name Herdr terminals and fill launch argv, so nothing
/// else is accepted.
pub fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Lines between the first two `---` lines.
fn frontmatter(text: &str) -> Vec<&str> {
    let mut fences = 0;
    let mut out = Vec::new();
    for line in text.lines() {
        if line == "---" {
            fences += 1;
            if fences == 2 {
                break;
            }
            continue;
        }
        if fences == 1 {
            out.push(line);
        }
    }
    out
}

fn strip_quotes(s: &str) -> String {
    let s = s.strip_prefix('"').unwrap_or(s);
    s.strip_suffix('"').unwrap_or(s).to_owned()
}

/// `key: value`, first match, quotes stripped (`fm_scalar`).
fn scalar(block: &[&str], key: &str) -> Option<String> {
    block.iter().find_map(|line| {
        line.strip_prefix(key)
            .and_then(|rest| rest.strip_prefix(':'))
            .map(|value| strip_quotes(value.trim_start_matches([' ', '\t'])))
    })
}

/// `key:` followed by `- item` lines (`fm_list`).
fn list(block: &[&str], key: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut inside = false;
    for line in block {
        if !inside {
            inside = line
                .strip_prefix(key)
                .is_some_and(|rest| rest.starts_with(':'));
            continue;
        }
        if line.starts_with(|c: char| c.is_ascii_alphabetic()) {
            break;
        }
        let trimmed = line.trim_start_matches([' ', '\t']);
        if let Some(item) = trimmed.strip_prefix('-') {
            items.push(strip_quotes(item.trim_start_matches([' ', '\t'])));
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZEUS: &str = r##"---
name: Zeus
aliases:
  - orchestrator
tier: orchestrator
color: "#d4a533"
model: deep
capabilities:
  - delegate
  - read
# a comment inside the list does not end it
handoffs:
  - gaia
  # comment
  - "hyperion"
does:
  - Route.
---

# Zeus

handoffs:
  - not-in-frontmatter
"##;

    #[test]
    fn reads_scalars_and_lists_like_lib_frontmatter() {
        let zeus = Deity::from_frontmatter("zeus", ZEUS);
        assert_eq!(zeus.name, "Zeus");
        assert_eq!(zeus.tier, "orchestrator");
        assert_eq!(zeus.model.as_deref(), Some("deep"));
        assert_eq!(zeus.harness, None);
        assert_eq!(zeus.handoffs, vec!["gaia", "hyperion"]);
        assert_eq!(zeus.capabilities, vec!["delegate", "read"]);
    }

    #[test]
    fn tier_defaults_to_specialist() {
        let text = "---\nname: Artemis\nharness: opencode\n---\n";
        let artemis = Deity::from_frontmatter("artemis", text);
        assert_eq!(artemis.tier, "specialist");
        assert_eq!(artemis.harness.as_deref(), Some("opencode"));
        assert!(artemis.handoffs.is_empty());
    }

    #[test]
    fn slugs_are_strict() {
        assert!(is_slug("artemis"));
        assert!(is_slug("a-1"));
        for bad in ["", "Artemis", "../zeus", "a b", "-a", "a/b", "1a"] {
            assert!(!is_slug(bad), "{bad:?} accepted");
        }
    }

    #[test]
    fn the_repository_roster_loads() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let roster = Roster::load(&root).unwrap();
        let zeus = roster.get("zeus").unwrap();
        assert_eq!(zeus.tier, "orchestrator");
        assert!(zeus.is_orchestrator());
        assert!(zeus.handoffs.contains(&"hyperion".to_owned()));
        assert_eq!(roster.get("artemis").unwrap().tier, "specialist");
    }

    fn linked(slug: &str, handoffs: &[&str]) -> Deity {
        Deity {
            slug: slug.into(),
            name: slug.into(),
            tier: DEFAULT_TIER.into(),
            harness: None,
            model: None,
            handoffs: handoffs.iter().map(|s| (*s).into()).collect(),
            capabilities: Vec::new(),
        }
    }

    #[test]
    fn reachable_follows_every_handoff_and_ends_on_a_cycle() {
        let roster = Roster::from_deities([
            linked("zeus", &["hyperion"]),
            linked("hyperion", &["artemis", "nobody"]),
            // A specialist's next hops count, and a cycle back ends the walk.
            linked("artemis", &["asclepius", "zeus", "hyperion"]),
            linked("asclepius", &["artemis"]),
            linked("hades", &[]),
        ]);
        assert_eq!(
            roster.reachable("zeus"),
            BTreeSet::from(["artemis", "asclepius", "hyperion"]),
            "zeus reaches through an executive and a specialist, never itself"
        );
        assert_eq!(
            roster.reachable("hyperion"),
            BTreeSet::from(["artemis", "asclepius", "zeus"]),
            "a handoff that is not a roster slug is skipped"
        );
        assert!(roster.reachable("hades").is_empty(), "no handoffs");
        assert!(roster.reachable("nobody").is_empty(), "not a roster slug");
    }

    /// The bridge lets Zeus delegate to the deities `hack/gen-plugin.sh`
    /// reaches through `handoffs`: its rendered Claude Code allowlist, plus
    /// the deities pinned to another harness, which the allowlist leaves out
    /// so that they go through the bridge.
    #[test]
    fn zeus_reaches_its_claude_allowlist_and_its_pinned_deities() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let roster = Roster::load(&root).unwrap();
        let agent = std::fs::read_to_string(root.join("plugins/agentheon/agents/zeus.md")).unwrap();
        let tools = agent
            .lines()
            .find_map(|line| line.strip_prefix("tools: "))
            .expect("should render a tools line");
        let list = tools
            .strip_prefix("Agent(")
            .and_then(|rest| rest.split_once(')'))
            .map(|(list, _)| list)
            .expect("should open with an Agent(...) allowlist");
        let native: BTreeSet<&str> = list
            .split(", ")
            .map(|name| name.strip_prefix("agentheon:").unwrap_or(name))
            .collect();
        let reachable = roster.reachable("zeus");
        let pinned: BTreeSet<&str> = reachable
            .iter()
            .copied()
            .filter(|slug| {
                roster
                    .get(slug)
                    .and_then(|d| d.harness.as_deref())
                    .is_some_and(|h| h != "claude")
            })
            .collect();
        assert!(pinned.contains("artemis"), "artemis is pinned to codex");
        assert!(
            native.is_disjoint(&pinned),
            "a pinned deity is no native subagent: {native:?} {pinned:?}"
        );
        let union: BTreeSet<&str> = native.union(&pinned).copied().collect();
        assert_eq!(union, reachable);
    }
}
