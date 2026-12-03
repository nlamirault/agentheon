// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! `agentheon.toml`: the launch table of ADR-0007. The bridge reads only what
//! it needs (default harness, eligible tiers, launch argv and env, models);
//! `hack/validate-agents.sh` stays the schema authority.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::Error;

/// The parts of `agentheon.toml` the bridge uses.
#[derive(Debug, Clone, Deserialize)]
pub struct LaunchTable {
    /// Harness of a deity that nothing else resolves.
    pub default_harness: String,
    /// One entry per `[harness.<id>]` table.
    #[serde(default)]
    pub harness: BTreeMap<String, Harness>,
}

/// One `[harness.<id>]` table.
#[derive(Debug, Clone, Deserialize)]
pub struct Harness {
    /// Deity tiers the harness may host.
    #[serde(default)]
    pub eligible_tiers: Vec<String>,
    /// Argv that launches a deity; may hold `{slug}`, `{plugin}`, `{persona}`.
    #[serde(default)]
    pub launch: Vec<String>,
    /// `KEY=VALUE` pairs set for the launch.
    #[serde(default)]
    pub launch_env: Vec<String>,
    /// Model id per model tier.
    #[serde(default)]
    pub models: BTreeMap<String, String>,
}

impl LaunchTable {
    /// Parse `agentheon.toml` from text.
    pub fn parse(path: &Path, text: &str) -> Result<Self, Error> {
        toml::from_str(text).map_err(|source| Error::Config {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Read `<root>/agentheon.toml`.
    pub fn load(root: &Path) -> Result<Self, Error> {
        let path = root.join("agentheon.toml");
        let text =
            std::fs::read_to_string(&path).map_err(|source| Error::io("read", &path, source))?;
        Self::parse(&path, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_subset_and_ignores_the_rest() {
        let text = r#"
default_harness = "hermes"
model_tiers = ["deep", "standard", "fast"]

[harness.opencode]
eligible_tiers = ["orchestrator", "executive", "specialist"]
launch = ["opencode", "run", "--agent", "{slug}"]

[harness.opencode.models]
deep = "opencode/claude-opus-5-5"

[harness.opencode.capabilities]
read = ["read"]

[harness.hermes]
eligible_tiers = ["specialist"]
launch = ["hermes", "-p", "{slug}", "chat"]
launch_env = ["A=1"]

[harness.hermes.toolsets]
specialist = ["{capabilities}"]
"#;
        let table = LaunchTable::parse(Path::new("agentheon.toml"), text).unwrap();
        assert_eq!(table.default_harness, "hermes");
        let opencode = &table.harness["opencode"];
        assert_eq!(opencode.launch[3], "{slug}");
        assert_eq!(opencode.models["deep"], "opencode/claude-opus-5-5");
        assert_eq!(table.harness["hermes"].launch_env, vec!["A=1"]);
    }

    #[test]
    fn the_repository_file_parses() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let table = LaunchTable::load(&root).unwrap();
        assert!(table.harness.contains_key(&table.default_harness));
        assert!(table.harness.contains_key("opencode"));
    }
}
