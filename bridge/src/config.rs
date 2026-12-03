// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! `agentheon.toml`: the launch table of ADR-0007. The bridge reads only what
//! it needs (default harness, plugin name, eligible tiers, launch argv and env,
//! task argv, persona path and env, models); `hack/validate-agents.sh` stays
//! the schema authority.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::Error;

/// The parts of `agentheon.toml` the bridge uses.
#[derive(Debug, Clone, Deserialize)]
pub struct LaunchTable {
    /// Harness of a deity that nothing else resolves.
    pub default_harness: String,
    /// Name of the plugin every harness installs; fills `{plugin}`.
    #[serde(default)]
    pub plugin: Option<String>,
    /// One entry per `[harness.<id>]` table.
    #[serde(default)]
    pub harness: BTreeMap<String, Harness>,
}

/// One `[harness.<id>]` table.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Harness {
    /// Deity tiers the harness may host.
    #[serde(default)]
    pub eligible_tiers: Vec<String>,
    /// Argv that launches a deity; may hold `{slug}`, `{plugin}`, `{persona}`,
    /// `{model}` and `{root}`.
    #[serde(default)]
    pub launch: Vec<String>,
    /// `KEY=VALUE` pairs set for the launch.
    #[serde(default)]
    pub launch_env: Vec<String>,
    /// Argv appended to `launch` to hand a deity its task in one headless run;
    /// `{task}` follows `--` or is bound to its option (`--opt={task}`).
    #[serde(default)]
    pub task: Vec<String>,
    /// Persona file of a deity, relative to the checkout, `{slug}` filled.
    #[serde(default)]
    pub persona: Option<String>,
    /// `KEY=VALUE` pairs the harness needs to find the persona files; `{root}`
    /// is the absolute path of the checkout.
    #[serde(default)]
    pub persona_env: Vec<String>,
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
plugin = "agentheon"

[harness.opencode]
eligible_tiers = ["orchestrator", "executive", "specialist"]
launch = ["opencode", "run", "--agent", "{slug}"]
task = ["--", "{task}"]
persona = "plugins/agentheon/opencode/agents/{slug}.md"
persona_env = ["OPENCODE_CONFIG_DIR={root}/plugins/agentheon/opencode"]

[harness.opencode.models]
deep = "opencode/claude-opus-5-5"

[harness.opencode.capabilities]
read = ["read"]

[harness.hermes]
eligible_tiers = ["specialist"]
launch = ["hermes", "-p", "{slug}", "chat"]
launch_env = ["A=1"]
task = ["--oneshot", "--query={task}"]

[harness.hermes.toolsets]
specialist = ["{capabilities}"]
"#;
        let table = LaunchTable::parse(Path::new("agentheon.toml"), text).unwrap();
        assert_eq!(table.default_harness, "hermes");
        assert_eq!(table.plugin.as_deref(), Some("agentheon"));
        let opencode = &table.harness["opencode"];
        assert_eq!(opencode.launch[3], "{slug}");
        assert_eq!(opencode.task, vec!["--", "{task}"]);
        assert_eq!(
            opencode.persona.as_deref(),
            Some("plugins/agentheon/opencode/agents/{slug}.md")
        );
        assert_eq!(
            opencode.persona_env,
            vec!["OPENCODE_CONFIG_DIR={root}/plugins/agentheon/opencode"]
        );
        assert_eq!(opencode.models["deep"], "opencode/claude-opus-5-5");
        let hermes = &table.harness["hermes"];
        assert_eq!(hermes.launch_env, vec!["A=1"]);
        assert_eq!(hermes.persona, None);
        assert!(hermes.persona_env.is_empty());
    }

    #[test]
    fn the_repository_file_parses() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let table = LaunchTable::load(&root).unwrap();
        assert!(table.harness.contains_key(&table.default_harness));
        assert_eq!(table.plugin.as_deref(), Some("agentheon"));
        for id in ["claude", "codex", "copilot", "grok", "opencode", "hermes"] {
            let harness = &table.harness[id];
            assert!(!harness.launch.is_empty(), "{id}: no launch");
            assert!(
                harness.task.iter().any(|arg| arg.contains("{task}")),
                "{id}: no {{task}}"
            );
        }
    }
}
