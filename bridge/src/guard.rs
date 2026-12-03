// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Guardrails, checked before any process starts (ADR-0007, Amendment to
//! ADR-0001): only roster slugs, only targets in the caller's `handoffs`, only
//! harnesses from the launch table, and only a harness that may host the
//! deity's tier.
//!
//! The caller's identity comes from the server's environment, set by the
//! plugin or the launcher, never from tool arguments: a deity cannot claim
//! another's `handoffs`.

use serde::Serialize;

use crate::config::{Harness, LaunchTable};
use crate::roster::{Deity, Roster, is_slug};

/// Environment variable naming the caller's roster slug.
pub const ENV_CALLER: &str = "AGENTHEON_CALLER";
/// Environment variable naming the harness the caller runs in.
pub const ENV_HARNESS: &str = "AGENTHEON_HARNESS";

/// The only launch placeholder the bridge fills today. `{plugin}` waits for
/// the plugin generator (#94) and `{persona}` for the persona adapters (#95).
const FILLABLE: &[&str] = &["slug"];

/// Largest handoff accepted, in bytes.
pub const MAX_HANDOFF_BYTES: usize = 256 * 1024;

/// Why a delegation was refused. Serialized as the `code` of the refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalCode {
    /// `AGENTHEON_CALLER` is not set.
    CallerUnset,
    /// `AGENTHEON_CALLER` is not a roster slug.
    UnknownCaller,
    /// `AGENTHEON_HARNESS` is not set.
    CallerHarnessUnset,
    /// The target is not a roster slug.
    UnknownDeity,
    /// The target is not in the caller's `handoffs`.
    NotInHandoffs,
    /// The resolved harness has no `[harness.<id>]` table.
    UnknownHarness,
    /// The resolved harness may not host the deity's tier.
    IneligibleTier,
    /// The resolved harness has no model for the deity's model tier.
    NoModel,
    /// The launch argv needs a value the bridge cannot fill yet.
    UnsupportedLaunch,
    /// The handoff text is not a section 1 handoff.
    InvalidHandoff,
    /// A tool argument is missing or out of range.
    InvalidArguments,
    /// No Herdr Core scope was set for the bridge.
    HerdrScopeUnresolved,
    /// No job has this id.
    UnknownJob,
    /// The job was started by another caller.
    NotYourJob,
}

/// A refused call, returned to the caller as an error tool result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Refusal {
    pub code: RefusalCode,
    pub error: String,
}

impl Refusal {
    pub fn new(code: RefusalCode, error: impl Into<String>) -> Self {
        Self {
            code,
            error: error.into(),
        }
    }
}

/// The caller as the server's environment names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallerEnv {
    /// `AGENTHEON_CALLER`.
    pub slug: Option<String>,
    /// `AGENTHEON_HARNESS`.
    pub harness: Option<String>,
}

impl CallerEnv {
    /// Read `AGENTHEON_CALLER` and `AGENTHEON_HARNESS`; empty means unset.
    pub fn from_env() -> Self {
        let get = |key| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
        Self {
            slug: get(ENV_CALLER),
            harness: get(ENV_HARNESS),
        }
    }
}

/// A resolved caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub slug: String,
    pub harness: String,
}

/// Everything needed to start a deity, all guardrails passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub caller: Caller,
    pub deity: Deity,
    pub harness: String,
    /// Launch argv with `{slug}` filled and `launch_env` as an `env` prefix;
    /// the task prompt is appended at launch.
    pub argv: Vec<String>,
}

/// Resolve the caller from the server's environment: its slug from
/// `AGENTHEON_CALLER`, the harness it runs in from `AGENTHEON_HARNESS`. Both
/// are required: guessing the harness (for example `default_harness`) could
/// start a deity on a harness nobody chose.
pub fn resolve_caller(
    roster: &Roster,
    table: &LaunchTable,
    env: &CallerEnv,
) -> Result<Caller, Refusal> {
    let Some(slug) = env.slug.as_deref() else {
        return Err(Refusal::new(
            RefusalCode::CallerUnset,
            format!(
                "{ENV_CALLER} is not set: the plugin or the launcher must name the calling deity in the server's environment"
            ),
        ));
    };
    if roster.get(slug).filter(|_| is_slug(slug)).is_none() {
        return Err(Refusal::new(
            RefusalCode::UnknownCaller,
            format!("{ENV_CALLER}={slug:?} is not a roster slug"),
        ));
    }
    let Some(harness) = env.harness.clone() else {
        return Err(Refusal::new(
            RefusalCode::CallerHarnessUnset,
            format!(
                "{ENV_HARNESS} is not set: the plugin or the launcher must name the caller's harness in the server's environment"
            ),
        ));
    };
    if !table.harness.contains_key(&harness) {
        return Err(Refusal::new(
            RefusalCode::UnknownHarness,
            format!(
                "the caller's harness {harness:?} is not in the launch table of agentheon.toml (known: {})",
                known(table)
            ),
        ));
    }
    Ok(Caller {
        slug: slug.to_owned(),
        harness,
    })
}

fn known(table: &LaunchTable) -> String {
    table.harness.keys().cloned().collect::<Vec<_>>().join(", ")
}

/// Check every guardrail for a delegation from the environment's caller to
/// `target`, and build its launch argv. Nothing is started here.
pub fn plan(
    roster: &Roster,
    table: &LaunchTable,
    env: &CallerEnv,
    target: &str,
) -> Result<Plan, Refusal> {
    let caller = resolve_caller(roster, table, env)?;
    let Some(deity) = roster.get(target).filter(|_| is_slug(target)) else {
        return Err(Refusal::new(
            RefusalCode::UnknownDeity,
            format!("{target:?} is not a roster slug"),
        ));
    };
    let caller_deity = roster.get(&caller.slug);
    if !caller_deity.is_some_and(|c| c.handoffs.iter().any(|h| h == target)) {
        return Err(Refusal::new(
            RefusalCode::NotInHandoffs,
            format!("{target:?} is not in {}'s handoffs", caller.slug),
        ));
    }
    let harness_id = deity
        .harness
        .clone()
        .unwrap_or_else(|| caller.harness.clone());
    let Some(harness) = table.harness.get(&harness_id) else {
        return Err(Refusal::new(
            RefusalCode::UnknownHarness,
            format!(
                "{target}'s harness {harness_id:?} is not in the launch table of agentheon.toml (known: {})",
                known(table)
            ),
        ));
    };
    if !harness.eligible_tiers.contains(&deity.tier) {
        return Err(Refusal::new(
            RefusalCode::IneligibleTier,
            format!(
                "harness {harness_id:?} cannot host {target} (tier {}): it hosts {} (ADR-0007)",
                deity.tier,
                harness.eligible_tiers.join(", ")
            ),
        ));
    }
    if let Some(model) = &deity.model
        && !harness.models.contains_key(model)
    {
        return Err(Refusal::new(
            RefusalCode::NoModel,
            format!(
                "harness {harness_id:?} has no model for {target}'s model tier {model:?} in agentheon.toml"
            ),
        ));
    }
    let argv = launch_argv(&harness_id, harness, deity)?;
    Ok(Plan {
        caller,
        deity: deity.clone(),
        harness: harness_id,
        argv,
    })
}

/// Every `{name}` in a string.
fn placeholders(s: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let name = &after[..close];
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            found.push(name);
        }
        rest = &after[close + 1..];
    }
    found
}

fn is_env_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Build the launch argv of a harness for a deity. Refuses a launch that
/// needs a placeholder the bridge cannot fill yet.
pub fn launch_argv(
    harness_id: &str,
    harness: &Harness,
    deity: &Deity,
) -> Result<Vec<String>, Refusal> {
    if harness.launch.is_empty() {
        return Err(Refusal::new(
            RefusalCode::UnsupportedLaunch,
            format!("harness {harness_id:?} has no launch command in agentheon.toml"),
        ));
    }
    let mut unfillable: Vec<&str> = harness
        .launch
        .iter()
        .chain(&harness.launch_env)
        .flat_map(|arg| placeholders(arg))
        .filter(|p| !FILLABLE.contains(p))
        .collect();
    unfillable.sort_unstable();
    unfillable.dedup();
    if !unfillable.is_empty() {
        let names = unfillable
            .iter()
            .map(|p| format!("{{{p}}}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(Refusal::new(
            RefusalCode::UnsupportedLaunch,
            format!(
                "harness {harness_id:?} launches with {names}, which the bridge cannot fill yet ({{plugin}} comes with #94, {{persona}} with #95)"
            ),
        ));
    }
    let fill = |arg: &String| arg.replace("{slug}", &deity.slug);
    let mut argv = Vec::new();
    if !harness.launch_env.is_empty() {
        argv.push("env".to_owned());
        for pair in &harness.launch_env {
            let valid = pair.split_once('=').is_some_and(|(key, _)| is_env_key(key));
            if !valid {
                return Err(Refusal::new(
                    RefusalCode::UnsupportedLaunch,
                    format!(
                        "harness {harness_id:?} has a launch_env entry {pair:?} that is not KEY=VALUE"
                    ),
                ));
            }
            argv.push(fill(pair));
        }
    }
    argv.extend(harness.launch.iter().map(fill));
    Ok(argv)
}

/// A handoff is the text of section 1 of `team/handoff-template.md`: it opens
/// with that section's heading, `heading` (`# Handoff`).
pub fn check_handoff(text: &str, heading: &str) -> Result<(), Refusal> {
    if text.len() > MAX_HANDOFF_BYTES {
        return Err(Refusal::new(
            RefusalCode::InvalidHandoff,
            format!(
                "handoff is {} bytes; the limit is {MAX_HANDOFF_BYTES}",
                text.len()
            ),
        ));
    }
    if text.contains('\0') {
        return Err(Refusal::new(
            RefusalCode::InvalidHandoff,
            "handoff holds a NUL byte",
        ));
    }
    let first = text
        .lines()
        .map(str::trim_end)
        .find(|l| !l.trim().is_empty());
    if first != Some(heading) {
        return Err(Refusal::new(
            RefusalCode::InvalidHandoff,
            format!(
                "handoff must be section 1 of team/handoff-template.md: its first line is `{heading}`"
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn deity(slug: &str, tier: &str, harness: Option<&str>, handoffs: &[&str]) -> Deity {
        Deity {
            slug: slug.into(),
            name: slug.into(),
            tier: tier.into(),
            harness: harness.map(Into::into),
            model: Some("standard".into()),
            handoffs: handoffs.iter().map(|s| (*s).into()).collect(),
        }
    }

    fn harness(tiers: &[&str], launch: &[&str]) -> Harness {
        Harness {
            eligible_tiers: tiers.iter().map(|s| (*s).into()).collect(),
            launch: launch.iter().map(|s| (*s).into()).collect(),
            launch_env: Vec::new(),
            models: BTreeMap::from([("standard".into(), "m".into()), ("deep".into(), "m".into())]),
        }
    }

    fn fixture() -> (Roster, LaunchTable) {
        let all = ["orchestrator", "executive", "specialist"];
        let roster = Roster::from_deities([
            deity(
                "zeus",
                "orchestrator",
                None,
                &["hera", "artemis", "argus", "themis", "atlas"],
            ),
            deity("hera", "executive", Some("codex"), &[]),
            deity("artemis", "specialist", Some("opencode"), &[]),
            deity("argus", "specialist", None, &[]),
            deity("themis", "specialist", Some("nowhere"), &[]),
            deity("atlas", "specialist", Some("claude"), &[]),
            deity("hades", "executive", None, &[]),
        ]);
        let table = LaunchTable {
            default_harness: "hermes".into(),
            harness: BTreeMap::from([
                (
                    "opencode".into(),
                    harness(&all, &["opencode", "run", "--agent", "{slug}"]),
                ),
                (
                    "hermes".into(),
                    harness(&all, &["hermes", "-p", "{slug}", "chat"]),
                ),
                (
                    "codex".into(),
                    harness(
                        &["specialist"],
                        &["codex", "exec", "-c", "model_instructions_file={persona}"],
                    ),
                ),
                (
                    "claude".into(),
                    harness(&all, &["claude", "--agent", "{plugin}:{slug}"]),
                ),
            ]),
        };
        (roster, table)
    }

    fn env(caller: &str, harness: Option<&str>) -> CallerEnv {
        CallerEnv {
            slug: Some(caller.into()),
            harness: harness.map(Into::into),
        }
    }

    fn refusal(target: &str, env: &CallerEnv) -> RefusalCode {
        let (roster, table) = fixture();
        plan(&roster, &table, env, target).unwrap_err().code
    }

    #[test]
    fn plans_a_delegation_with_slug_filled() {
        let (roster, table) = fixture();
        let plan = plan(&roster, &table, &env("zeus", Some("opencode")), "artemis").unwrap();
        assert_eq!(plan.harness, "opencode");
        assert_eq!(plan.argv, vec!["opencode", "run", "--agent", "artemis"]);
        assert_eq!(plan.caller.harness, "opencode");
    }

    #[test]
    fn unknown_slug_is_refused() {
        assert_eq!(
            refusal("nobody", &env("zeus", Some("opencode"))),
            RefusalCode::UnknownDeity
        );
        assert_eq!(
            refusal("../zeus", &env("zeus", Some("opencode"))),
            RefusalCode::UnknownDeity
        );
    }

    #[test]
    fn target_outside_handoffs_is_refused() {
        assert_eq!(
            refusal("hades", &env("zeus", Some("opencode"))),
            RefusalCode::NotInHandoffs
        );
        // A specialist with no handoffs cannot delegate at all.
        assert_eq!(
            refusal("zeus", &env("artemis", Some("opencode"))),
            RefusalCode::NotInHandoffs
        );
    }

    #[test]
    fn unknown_harness_is_refused() {
        // Declared by the target.
        assert_eq!(
            refusal("themis", &env("zeus", Some("opencode"))),
            RefusalCode::UnknownHarness
        );
        // Claimed by the caller's environment.
        assert_eq!(
            refusal("argus", &env("zeus", Some("emacs"))),
            RefusalCode::UnknownHarness
        );
    }

    #[test]
    fn ineligible_tier_is_refused_declared_or_inherited() {
        // hera (executive) declares codex, which hosts specialists only.
        assert_eq!(
            refusal("hera", &env("zeus", Some("opencode"))),
            RefusalCode::IneligibleTier
        );
        // zeus -> hades would inherit codex from a Codex caller: refused too.
        let (mut roster, table) = fixture();
        let mut zeus = roster.get("zeus").unwrap().clone();
        zeus.handoffs.push("hades".into());
        roster = Roster::from_deities([zeus, roster.get("hades").unwrap().clone()]);
        let code = plan(&roster, &table, &env("zeus", Some("codex")), "hades")
            .unwrap_err()
            .code;
        assert_eq!(code, RefusalCode::IneligibleTier);
    }

    #[test]
    fn unfillable_placeholders_are_refused() {
        let caller = env("zeus", Some("opencode"));
        let (roster, table) = fixture();
        assert_eq!(
            plan(&roster, &table, &caller, "atlas").unwrap_err().code,
            RefusalCode::UnsupportedLaunch
        );
        // argus inherits the caller's harness: codex needs {persona}.
        let err = plan(&roster, &table, &env("zeus", Some("codex")), "argus").unwrap_err();
        assert_eq!(err.code, RefusalCode::UnsupportedLaunch);
        assert!(err.error.contains("{persona}"), "{}", err.error);
    }

    #[test]
    fn missing_model_is_refused() {
        let (roster, mut table) = fixture();
        table.harness.get_mut("opencode").unwrap().models.clear();
        let err = plan(&roster, &table, &env("zeus", Some("opencode")), "artemis").unwrap_err();
        assert_eq!(err.code, RefusalCode::NoModel);
    }

    #[test]
    fn caller_must_be_set_and_known() {
        assert_eq!(
            refusal("artemis", &CallerEnv::default()),
            RefusalCode::CallerUnset
        );
        assert_eq!(
            refusal("artemis", &env("nobody", Some("opencode"))),
            RefusalCode::UnknownCaller
        );
    }

    #[test]
    fn caller_harness_must_be_set() {
        // Never guessed from the caller's `harness:` or `default_harness`.
        let (roster, table) = fixture();
        let err = resolve_caller(&roster, &table, &env("atlas", None)).unwrap_err();
        assert_eq!(err.code, RefusalCode::CallerHarnessUnset);
        assert_eq!(
            refusal("artemis", &env("zeus", None)),
            RefusalCode::CallerHarnessUnset
        );
    }

    #[test]
    fn launch_env_becomes_an_env_prefix() {
        let mut h = harness(&["specialist"], &["copilot", "--agent", "{slug}"]);
        h.launch_env = vec!["COPILOT_AUTO_UPDATE=false".into()];
        let d = deity("argus", "specialist", None, &[]);
        assert_eq!(
            launch_argv("copilot", &h, &d).unwrap(),
            vec![
                "env",
                "COPILOT_AUTO_UPDATE=false",
                "copilot",
                "--agent",
                "argus"
            ]
        );
        h.launch_env = vec!["not a pair".into()];
        assert_eq!(
            launch_argv("copilot", &h, &d).unwrap_err().code,
            RefusalCode::UnsupportedLaunch
        );
    }

    #[test]
    fn handoff_must_be_section_one() {
        let heading = "# Handoff";
        assert!(check_handoff("\n# Handoff\n\n| Field | Value |\n", heading).is_ok());
        for bad in ["do the thing", "", "# Handoff notes\n", "## Handoff\n"] {
            assert_eq!(
                check_handoff(bad, heading).unwrap_err().code,
                RefusalCode::InvalidHandoff,
                "{bad:?}"
            );
        }
        let big = format!("# Handoff\n{}", "x".repeat(MAX_HANDOFF_BYTES));
        assert_eq!(
            check_handoff(&big, heading).unwrap_err().code,
            RefusalCode::InvalidHandoff
        );
    }
}
