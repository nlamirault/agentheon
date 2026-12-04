// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Guardrails, checked before any process starts (ADR-0007, Amendment to
//! ADR-0001): only a caller with the `delegate` capability, only roster slugs,
//! only targets the caller may reach through its `handoffs`, only harnesses
//! from the launch table, only a harness that may host the deity's tier, and
//! only a deity whose persona file exists for that harness.
//!
//! The caller's identity comes from the server's environment, set by the
//! plugin or the launcher, never from tool arguments: a deity cannot claim
//! another's `handoffs`. That identity is fixed for the server process, one
//! per session, and an MCP `tools/call` names no subagent: in a Zeus session,
//! an executive running as a native subagent calls as `zeus`. So the
//! orchestrator may reach every deity of its `handoffs`, transitively, the set
//! of its Claude Code allowlist, and an executive its direct `handoffs` only
//! (ADR-0007, amendment of 2026-12-04): the two-tier rule of ADR-0004 is a
//! prompt rule for bridge calls.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::{Harness, LaunchTable};
use crate::roster::{Deity, Roster, is_slug};

/// Environment variable naming the caller's roster slug.
pub const ENV_CALLER: &str = "AGENTHEON_CALLER";
/// Environment variable naming the harness the caller runs in.
pub const ENV_HARNESS: &str = "AGENTHEON_HARNESS";
/// Environment variable naming the Agentheon checkout when `--root` is not
/// given: an installed plugin is a copy of `plugins/agentheon/` only, with no
/// checkout above it.
pub const ENV_ROOT: &str = "AGENTHEON_ROOT";
/// Environment variable naming the deities' working directory when
/// `--workdir` is not given.
pub const ENV_WORKDIR: &str = "AGENTHEON_WORKDIR";
/// Set by an Agent Plugins client for a server it starts from a plugin's
/// `mcp.json`: the installed plugin copy (Agent Plugins 1.0.0, §9.1).
pub const ENV_PLUGIN_ROOT: &str = "PLUGIN_ROOT";

/// Placeholders that `launch`, `launch_env` and `persona_env` may hold.
const LAUNCH_PLACEHOLDERS: &[&str] = &["slug", "plugin", "persona", "model", "root"];
/// The one placeholder of `task`: the task text, as one argument.
const TASK: &str = "task";

/// The capability a caller needs to delegate.
const DELEGATE: &str = "delegate";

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
    /// The caller has no `delegate` capability.
    CallerCannotDelegate,
    /// Neither `--root` nor `AGENTHEON_ROOT` names the Agentheon checkout.
    RootUnresolved,
    /// The target is not a roster slug.
    UnknownDeity,
    /// The caller may not reach the target: for the orchestrator, no chain of
    /// `handoffs` leads to it; for any other caller, it is not a direct
    /// handoff.
    NotInHandoffs,
    /// The resolved harness has no `[harness.<id>]` table.
    UnknownHarness,
    /// The resolved harness may not host the deity's tier.
    IneligibleTier,
    /// The resolved harness has no model for the deity's model tier.
    NoModel,
    /// The launch or task argv needs a value the bridge cannot fill.
    UnsupportedLaunch,
    /// The deity has no persona file for the resolved harness.
    MissingPersona,
    /// The handoff text is not a section 1 handoff.
    InvalidHandoff,
    /// A tool argument is missing or out of range.
    InvalidArguments,
    /// No Herdr Core scope was set for the bridge.
    HerdrScopeUnresolved,
    /// No working directory was given to a bridge started inside a plugin.
    WorkdirUnresolved,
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

/// How a deity is started in its harness, every placeholder but `{task}`
/// filled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    /// `launch` with `launch_env` and `persona_env` as an `env` prefix.
    pub argv: Vec<String>,
    /// `task`, `{task}` still unfilled; see [`Launch::command`].
    pub task: Vec<String>,
    /// Absolute path of the deity's persona file, when the harness has one.
    pub persona: Option<PathBuf>,
}

impl Launch {
    /// The full argv: the launch argv, then the task argv with `{task}`
    /// replaced by `task`, as one argument. The task text is never scanned
    /// for placeholders.
    pub fn command(&self, task: &str) -> Vec<String> {
        let values = BTreeMap::from([(TASK, task.to_owned())]);
        self.argv
            .iter()
            .cloned()
            .chain(self.task.iter().map(|arg| fill(arg, &values)))
            .collect()
    }
}

/// Everything needed to start a deity, all guardrails passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub caller: Caller,
    pub deity: Deity,
    pub harness: String,
    pub launch: Launch,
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
    // Only Zeus and the executives delegate: a specialist's `handoffs` name
    // its next hops, not deities it may start (ADR-0004).
    let can_delegate = roster
        .get(slug)
        .is_some_and(|d| d.capabilities.iter().any(|c| c == DELEGATE));
    if !can_delegate {
        return Err(Refusal::new(
            RefusalCode::CallerCannotDelegate,
            format!("{slug} has no `{DELEGATE}` capability: it cannot delegate"),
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
/// `target`, and build its launch from the checkout at `root`. Nothing is
/// started here.
pub fn plan(
    roster: &Roster,
    table: &LaunchTable,
    env: &CallerEnv,
    target: &str,
    root: &Path,
) -> Result<Plan, Refusal> {
    let caller = resolve_caller(roster, table, env)?;
    let Some(deity) = roster.get(target).filter(|_| is_slug(target)) else {
        return Err(Refusal::new(
            RefusalCode::UnknownDeity,
            format!("{target:?} is not a roster slug"),
        ));
    };
    check_reach(roster, &caller, target)?;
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
    let checkout = Checkout {
        root,
        plugin: table.plugin.as_deref(),
    };
    let launch = launch(&harness_id, harness, deity, &checkout)?;
    Ok(Plan {
        caller,
        deity: deity.clone(),
        harness: harness_id,
        launch,
    })
}

/// Whether the caller may delegate to `target`, a roster slug. The
/// orchestrator reaches every deity of its `handoffs`, transitively
/// ([`Roster::reachable`]); any other caller reaches its direct `handoffs`.
fn check_reach(roster: &Roster, caller: &Caller, target: &str) -> Result<(), Refusal> {
    let Some(deity) = roster.get(&caller.slug) else {
        return Err(Refusal::new(
            RefusalCode::UnknownCaller,
            format!("{ENV_CALLER}={:?} is not a roster slug", caller.slug),
        ));
    };
    if deity.is_orchestrator() {
        if roster.reachable(&deity.slug).contains(target) {
            return Ok(());
        }
        return Err(Refusal::new(
            RefusalCode::NotInHandoffs,
            format!(
                "{target:?} is not reachable through {}'s handoffs",
                deity.slug
            ),
        ));
    }
    if deity.handoffs.iter().any(|h| h == target) {
        return Ok(());
    }
    Err(Refusal::new(
        RefusalCode::NotInHandoffs,
        format!(
            "{target:?} is not in {}'s handoffs: a {} delegates to its direct handoffs only",
            deity.slug, deity.tier
        ),
    ))
}

/// What a launch is filled from, besides the deity and its harness.
#[derive(Clone, Copy, Debug)]
pub struct Checkout<'a> {
    /// Absolute path of the Agentheon checkout: fills `{root}`, and anchors
    /// the persona path.
    pub root: &'a Path,
    /// The root `plugin` of `agentheon.toml`: fills `{plugin}`.
    pub plugin: Option<&'a str>,
}

/// Whether `name` may be the name of a `{name}` placeholder.
fn is_placeholder_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Every `{name}` in a string.
fn placeholders(s: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let name = &after[..close];
        if is_placeholder_name(name) {
            found.push(name);
        }
        rest = &after[close + 1..];
    }
    found
}

/// Replace every `{name}` of `template` found in `values`, in one pass: a
/// value is copied as it is, never scanned again, and an unknown `{name}`
/// stays literal.
fn fill(template: &str, values: &BTreeMap<&str, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &after[..close];
        match values.get(name).filter(|_| is_placeholder_name(name)) {
            Some(value) => out.push_str(value),
            None => out.push_str(&rest[open..=open + 1 + close]),
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

fn is_env_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `task` hands over `{task}` safely: exactly once, as the argument
/// right after `--` or bound to its option (`--opt={task}`), so a task that
/// starts with `-` is never read as a flag. The rule of
/// `hack/validate-agents.sh`.
fn task_is_safe(task: &[String]) -> bool {
    let holders: Vec<usize> = task
        .iter()
        .enumerate()
        .filter(|(_, arg)| arg.contains("{task}"))
        .map(|(i, _)| i)
        .collect();
    let [i] = holders.as_slice() else {
        return false;
    };
    let arg = task[*i].as_str();
    let after_dashes = arg == "{task}" && *i > 0 && task[*i - 1] == "--";
    let bound = arg
        .strip_prefix("--")
        .and_then(|rest| rest.strip_suffix("={task}"))
        .is_some_and(|opt| {
            !opt.is_empty() && opt.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    after_dashes || bound
}

fn unsupported(harness_id: &str, reason: impl std::fmt::Display) -> Refusal {
    Refusal::new(
        RefusalCode::UnsupportedLaunch,
        format!("harness {harness_id:?} cannot be launched: {reason}"),
    )
}

/// The values the launch placeholders take for `deity` in `harness`. A
/// placeholder whose value cannot be known is left out, and refused by
/// [`launch`] only when an argument needs it.
fn launch_values(
    harness_id: &str,
    harness: &Harness,
    deity: &Deity,
    checkout: &Checkout<'_>,
) -> Result<BTreeMap<&'static str, String>, Refusal> {
    let Some(root) = checkout.root.to_str() else {
        return Err(unsupported(
            harness_id,
            format!("the checkout path {} is not UTF-8", checkout.root.display()),
        ));
    };
    let mut values = BTreeMap::from([("slug", deity.slug.clone()), ("root", root.to_owned())]);
    if let Some(plugin) = checkout.plugin.filter(|p| !p.is_empty()) {
        values.insert("plugin", plugin.to_owned());
    }
    if let Some(model) = deity.model.as_ref().and_then(|m| harness.models.get(m)) {
        values.insert("model", model.clone());
    }
    if let Some(persona) = &harness.persona {
        let relative = fill(persona, &BTreeMap::from([("slug", deity.slug.clone())]));
        let path = checkout.root.join(relative);
        let Some(path) = path.to_str() else {
            return Err(unsupported(
                harness_id,
                format!("the persona path {} is not UTF-8", path.display()),
            ));
        };
        values.insert("persona", path.to_owned());
    }
    Ok(values)
}

/// Build the launch of a harness for a deity: fill `{slug}`, `{plugin}`,
/// `{persona}`, `{model}` and `{root}` in `launch`, `launch_env` and
/// `persona_env`, check the `task` argv, and check that the deity's persona
/// file exists. Refuses anything it cannot fill or check; nothing is started.
pub fn launch(
    harness_id: &str,
    harness: &Harness,
    deity: &Deity,
    checkout: &Checkout<'_>,
) -> Result<Launch, Refusal> {
    if harness.launch.is_empty() {
        return Err(unsupported(
            harness_id,
            "no `launch` command in agentheon.toml",
        ));
    }
    if harness.task.is_empty() {
        return Err(unsupported(
            harness_id,
            "no `task` argv in agentheon.toml to hand the deity its task",
        ));
    }
    let task_only = harness
        .task
        .iter()
        .flat_map(|arg| placeholders(arg))
        .all(|p| p == TASK);
    if !task_only || !task_is_safe(&harness.task) {
        return Err(unsupported(
            harness_id,
            "its `task` must hold {task} and nothing else to fill, once, right after \"--\" or as \"--<option>={task}\"",
        ));
    }
    let values = launch_values(harness_id, harness, deity, checkout)?;

    let mut missing: Vec<&str> = harness
        .launch
        .iter()
        .chain(&harness.launch_env)
        .chain(&harness.persona_env)
        .flat_map(|arg| placeholders(arg))
        .filter(|p| !LAUNCH_PLACEHOLDERS.contains(p) || !values.contains_key(p))
        .collect();
    missing.sort_unstable();
    missing.dedup();
    if missing.contains(&"model") && deity.model.is_none() {
        return Err(Refusal::new(
            RefusalCode::NoModel,
            format!(
                "harness {harness_id:?} launches with {{model}}, and {} has no `model:` tier",
                deity.slug
            ),
        ));
    }
    if let Some(name) = missing.first() {
        let why = match *name {
            "plugin" => "agentheon.toml has no root `plugin`".to_owned(),
            "persona" => "its table has no `persona`".to_owned(),
            "model" => format!("no model for {}'s tier", deity.slug),
            other => format!("{{{other}}} is not a launch placeholder"),
        };
        return Err(unsupported(
            harness_id,
            format!("it needs {{{name}}}, and {why}"),
        ));
    }

    let mut argv = vec!["env".to_owned()];
    for pair in harness.launch_env.iter().chain(&harness.persona_env) {
        let valid = pair.split_once('=').is_some_and(|(key, _)| is_env_key(key));
        if !valid {
            return Err(unsupported(
                harness_id,
                format!("the environment entry {pair:?} is not KEY=VALUE"),
            ));
        }
        argv.push(fill(pair, &values));
    }
    // The deity's own identity, last so that nothing overrides it: a bridge
    // started in the deity's session (a plugin's mcp.json) acts as the deity,
    // never as its caller or as an identity exported in the login environment.
    argv.push(format!("{ENV_CALLER}={}", deity.slug));
    argv.push(format!("{ENV_HARNESS}={harness_id}"));
    argv.extend(harness.launch.iter().map(|arg| fill(arg, &values)));

    let persona = values.get("persona").map(PathBuf::from);
    if let Some(path) = &persona
        && !path.is_file()
    {
        return Err(Refusal::new(
            RefusalCode::MissingPersona,
            format!(
                "{} has no persona for harness {harness_id:?}: {} does not exist (hack/gen-manifests.sh renders one only for an eligible tier; run `make plugin`)",
                deity.slug,
                path.display()
            ),
        ));
    }
    Ok(Launch {
        argv,
        task: harness.task.clone(),
        persona,
    })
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
            capabilities: if tier == "specialist" {
                strings(&["read"])
            } else {
                strings(&["delegate", "read"])
            },
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).into()).collect()
    }

    fn harness(tiers: &[&str], launch: &[&str]) -> Harness {
        Harness {
            eligible_tiers: strings(tiers),
            launch: strings(launch),
            task: strings(&["--", "{task}"]),
            models: BTreeMap::from([
                ("standard".into(), "m-standard".into()),
                ("deep".into(), "m-deep".into()),
            ]),
            ..Harness::default()
        }
    }

    /// A checkout in a temporary directory, with the persona files the
    /// fixture's harnesses point at. Its name holds `{model}`, which must stay
    /// literal wherever the root is filled in.
    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        roster: Roster,
        table: LaunchTable,
    }

    fn persona_file(root: &Path, relative: &str) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "persona\n").unwrap();
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("check{model}out");
        for slug in ["artemis", "argus", "atlas"] {
            persona_file(&root, &format!("p/opencode/{slug}.md"));
            persona_file(&root, &format!("p/codex/{slug}.md"));
            persona_file(&root, &format!("p/claude/{slug}.md"));
        }
        let all = ["orchestrator", "executive", "specialist"];
        let roster = Roster::from_deities([
            deity(
                "zeus",
                "orchestrator",
                None,
                &["hera", "artemis", "argus", "themis", "atlas", "hermes"],
            ),
            deity("hera", "executive", Some("codex"), &[]),
            deity("artemis", "specialist", Some("opencode"), &[]),
            deity("argus", "specialist", None, &[]),
            deity("themis", "specialist", Some("nowhere"), &[]),
            deity("atlas", "specialist", Some("claude"), &[]),
            deity("hermes", "specialist", Some("opencode"), &[]),
            deity("hades", "executive", None, &[]),
        ]);
        let mut opencode = harness(&all, &["opencode", "run", "--agent", "{slug}"]);
        opencode.persona = Some("p/opencode/{slug}.md".into());
        opencode.persona_env = strings(&["OPENCODE_CONFIG_DIR={root}/p/opencode"]);
        let mut hermes = harness(&all, &["hermes", "-p", "{slug}", "chat"]);
        hermes.task = strings(&["--oneshot", "--query={task}"]);
        let mut codex = harness(
            &["specialist"],
            &[
                "codex",
                "exec",
                "-m",
                "{model}",
                "-c",
                "model_instructions_file={persona}",
            ],
        );
        codex.persona = Some("p/codex/{slug}.md".into());
        let mut claude = harness(&all, &["claude", "--agent", "{plugin}:{slug}"]);
        claude.task = strings(&["-p", "--", "{task}"]);
        claude.persona = Some("p/claude/{slug}.md".into());
        let table = LaunchTable {
            default_harness: "hermes".into(),
            plugin: Some("agentheon".into()),
            harness: BTreeMap::from([
                ("opencode".into(), opencode),
                ("hermes".into(), hermes),
                ("codex".into(), codex),
                ("claude".into(), claude),
            ]),
        };
        Fixture {
            _dir: dir,
            root,
            roster,
            table,
        }
    }

    impl Fixture {
        fn plan(&self, env: &CallerEnv, target: &str) -> Result<Plan, Refusal> {
            plan(&self.roster, &self.table, env, target, &self.root)
        }

        fn root(&self) -> String {
            self.root.to_str().unwrap().to_owned()
        }
    }

    fn env(caller: &str, harness: Option<&str>) -> CallerEnv {
        CallerEnv {
            slug: Some(caller.into()),
            harness: harness.map(Into::into),
        }
    }

    fn refusal(target: &str, env: &CallerEnv) -> RefusalCode {
        fixture().plan(env, target).unwrap_err().code
    }

    #[test]
    fn plans_an_opencode_delegation_with_its_persona_env() {
        let fx = fixture();
        let plan = fx.plan(&env("zeus", Some("opencode")), "artemis").unwrap();
        assert_eq!(plan.harness, "opencode");
        assert_eq!(plan.caller.harness, "opencode");
        let root = fx.root();
        assert_eq!(
            plan.launch.argv,
            vec![
                "env".to_owned(),
                format!("OPENCODE_CONFIG_DIR={root}/p/opencode"),
                "AGENTHEON_CALLER=artemis".into(),
                "AGENTHEON_HARNESS=opencode".into(),
                "opencode".into(),
                "run".into(),
                "--agent".into(),
                "artemis".into(),
            ]
        );
        assert_eq!(
            plan.launch.persona,
            Some(fx.root.join("p/opencode/artemis.md"))
        );
        // The root's literal `{model}` was not filled a second time.
        assert!(root.contains("check{model}out"), "{root}");
    }

    #[test]
    fn fills_plugin_persona_and_model() {
        let fx = fixture();
        // argus inherits the caller's harness, codex: model and persona.
        let plan = fx.plan(&env("zeus", Some("codex")), "argus").unwrap();
        assert_eq!(
            plan.launch.command("do it"),
            vec![
                "env".to_owned(),
                "AGENTHEON_CALLER=argus".into(),
                "AGENTHEON_HARNESS=codex".into(),
                "codex".into(),
                "exec".into(),
                "-m".into(),
                "m-standard".into(),
                "-c".into(),
                format!("model_instructions_file={}/p/codex/argus.md", fx.root()),
                "--".into(),
                "do it".into(),
            ]
        );
        // atlas declares claude: {plugin}:{slug}, and its task option.
        let plan = fx.plan(&env("zeus", Some("opencode")), "atlas").unwrap();
        assert_eq!(
            plan.launch.command("go"),
            vec![
                "env",
                "AGENTHEON_CALLER=atlas",
                "AGENTHEON_HARNESS=claude",
                "claude",
                "--agent",
                "agentheon:atlas",
                "-p",
                "--",
                "go"
            ]
        );
    }

    #[test]
    fn the_task_is_one_argument_and_never_a_flag_or_a_template() {
        let fx = fixture();
        let task = "--help {slug} {model} {task}";
        let plan = fx.plan(&env("zeus", Some("opencode")), "artemis").unwrap();
        let argv = plan.launch.command(task);
        assert_eq!(argv[argv.len() - 2..], ["--".to_owned(), task.to_owned()]);
        // Hermes binds it to --query: one argument, nothing filled inside.
        let plan = fx.plan(&env("zeus", Some("hermes")), "argus").unwrap();
        assert_eq!(
            plan.launch.command(task),
            vec![
                "env".to_owned(),
                "AGENTHEON_CALLER=argus".into(),
                "AGENTHEON_HARNESS=hermes".into(),
                "hermes".into(),
                "-p".into(),
                "argus".into(),
                "chat".into(),
                "--oneshot".into(),
                format!("--query={task}"),
            ]
        );
        assert_eq!(plan.launch.persona, None);
    }

    #[test]
    fn unsafe_or_missing_task_is_refused() {
        let d = deity("argus", "specialist", None, &[]);
        let fx = fixture();
        let checkout = Checkout {
            root: &fx.root,
            plugin: Some("agentheon"),
        };
        let unsafe_tasks: [&[&str]; 8] = [
            &[],
            &["{task}"],
            &["-q", "{task}"],
            &["--", "{task}", "{task}"],
            &["--q {task}"],
            &["-q={task}"],
            &["--", "prefix {task}"],
            &["--as={slug}", "--", "{task}"],
        ];
        for task in unsafe_tasks {
            let mut h = harness(&["specialist"], &["x", "{slug}"]);
            h.task = strings(task);
            let err = launch("x", &h, &d, &checkout).unwrap_err();
            assert_eq!(err.code, RefusalCode::UnsupportedLaunch, "{task:?}");
        }
        let safe_tasks: [&[&str]; 3] = [
            &["--", "{task}"],
            &["--query={task}"],
            &["-p", "--", "{task}"],
        ];
        for task in safe_tasks {
            let mut h = harness(&["specialist"], &["x", "{slug}"]);
            h.task = strings(task);
            assert!(launch("x", &h, &d, &checkout).is_ok(), "{task:?}");
        }
    }

    #[test]
    fn a_missing_persona_is_refused_before_any_launch() {
        let fx = fixture();
        // hermes the deity has no persona file for opencode.
        let err = fx
            .plan(&env("zeus", Some("opencode")), "hermes")
            .unwrap_err();
        assert_eq!(err.code, RefusalCode::MissingPersona);
        assert!(err.error.contains("p/opencode/hermes.md"), "{}", err.error);
    }

    #[test]
    fn unfillable_placeholders_are_refused() {
        let fx = fixture();
        let d = deity("argus", "specialist", None, &[]);
        let checkout = Checkout {
            root: &fx.root,
            plugin: None,
        };
        // {plugin} without a root `plugin`.
        let h = harness(&["specialist"], &["claude", "--agent", "{plugin}:{slug}"]);
        let err = launch("claude", &h, &d, &checkout).unwrap_err();
        assert_eq!(err.code, RefusalCode::UnsupportedLaunch);
        assert!(err.error.contains("{plugin}"), "{}", err.error);
        // {persona} without a `persona`.
        let h = harness(&["specialist"], &["grok", "--agent", "{persona}"]);
        let err = launch("grok", &h, &d, &checkout).unwrap_err();
        assert!(err.error.contains("{persona}"), "{}", err.error);
        // An unknown placeholder, in the launch or in the task.
        let h = harness(&["specialist"], &["x", "{nope}"]);
        assert_eq!(
            launch("x", &h, &d, &checkout).unwrap_err().code,
            RefusalCode::UnsupportedLaunch
        );
        // {task} belongs to the task argv only.
        let h = harness(&["specialist"], &["x", "{task}"]);
        assert_eq!(
            launch("x", &h, &d, &checkout).unwrap_err().code,
            RefusalCode::UnsupportedLaunch
        );
    }

    #[test]
    fn model_without_a_tier_is_refused() {
        let fx = fixture();
        let checkout = Checkout {
            root: &fx.root,
            plugin: None,
        };
        let mut d = deity("argus", "specialist", None, &[]);
        d.model = None;
        let h = harness(&["specialist"], &["codex", "-m", "{model}"]);
        assert_eq!(
            launch("codex", &h, &d, &checkout).unwrap_err().code,
            RefusalCode::NoModel
        );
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
        // An executive cannot delegate outside its handoffs (it has none).
        assert_eq!(
            refusal("artemis", &env("hades", Some("opencode"))),
            RefusalCode::NotInHandoffs
        );
    }

    /// Zeus -> hyperion (executive) -> artemis (specialist) -> atlas, its next
    /// hop, plus a cycle back to zeus and next hops that break another
    /// guardrail. argus is reachable from nobody.
    fn chain() -> Fixture {
        let mut fx = fixture();
        fx.roster = Roster::from_deities([
            deity("zeus", "orchestrator", None, &["hyperion"]),
            deity("hyperion", "executive", None, &["artemis"]),
            deity(
                "artemis",
                "specialist",
                Some("opencode"),
                &["atlas", "zeus", "hera", "themis", "hermes"],
            ),
            deity("atlas", "specialist", Some("claude"), &[]),
            deity("argus", "specialist", None, &[]),
            deity("hera", "executive", Some("codex"), &[]),
            deity("themis", "specialist", Some("nowhere"), &[]),
            deity("hermes", "specialist", Some("opencode"), &[]),
        ]);
        fx
    }

    #[test]
    fn the_orchestrator_reaches_its_handoffs_transitively() {
        let fx = chain();
        let zeus = env("zeus", Some("opencode"));
        // Two hops, through an executive.
        let plan = fx.plan(&zeus, "artemis").unwrap();
        assert_eq!(plan.harness, "opencode");
        assert_eq!(plan.caller.slug, "zeus");
        // Three hops, through a specialist's next hop, as gen-plugin's closure.
        assert_eq!(fx.plan(&zeus, "atlas").unwrap().harness, "claude");
        let err = fx.plan(&zeus, "argus").unwrap_err();
        assert_eq!(err.code, RefusalCode::NotInHandoffs);
        assert!(err.error.contains("not reachable"), "{}", err.error);
    }

    #[test]
    fn an_executive_reaches_its_direct_handoffs_only() {
        let fx = chain();
        let hyperion = env("hyperion", Some("claude"));
        assert_eq!(fx.plan(&hyperion, "artemis").unwrap().harness, "opencode");
        let err = fx.plan(&hyperion, "atlas").unwrap_err();
        assert_eq!(err.code, RefusalCode::NotInHandoffs);
        assert!(err.error.contains("direct handoffs only"), "{}", err.error);
    }

    #[test]
    fn a_transitive_target_passes_every_other_guardrail() {
        let fx = chain();
        let zeus = env("zeus", Some("opencode"));
        let cases = [
            ("hera", RefusalCode::IneligibleTier),
            ("themis", RefusalCode::UnknownHarness),
            ("hermes", RefusalCode::MissingPersona),
            ("nobody", RefusalCode::UnknownDeity),
        ];
        for (target, code) in cases {
            assert_eq!(fx.plan(&zeus, target).unwrap_err().code, code, "{target}");
        }
        // A specialist that reaches a deity still has no delegate capability.
        let err = fx
            .plan(&env("artemis", Some("opencode")), "atlas")
            .unwrap_err();
        assert_eq!(err.code, RefusalCode::CallerCannotDelegate);
    }

    #[test]
    fn a_caller_without_the_delegate_capability_is_refused() {
        // A specialist's handoffs are next hops: it has no delegate capability.
        let mut fx = fixture();
        let mut artemis = fx.roster.get("artemis").unwrap().clone();
        artemis.handoffs = vec!["argus".into()];
        let argus = fx.roster.get("argus").unwrap().clone();
        fx.roster = Roster::from_deities([artemis, argus]);
        let err = fx
            .plan(&env("artemis", Some("opencode")), "argus")
            .unwrap_err();
        assert_eq!(err.code, RefusalCode::CallerCannotDelegate);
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
        let mut fx = fixture();
        let mut zeus = fx.roster.get("zeus").unwrap().clone();
        zeus.handoffs.push("hades".into());
        fx.roster = Roster::from_deities([zeus, fx.roster.get("hades").unwrap().clone()]);
        let code = fx
            .plan(&env("zeus", Some("codex")), "hades")
            .unwrap_err()
            .code;
        assert_eq!(code, RefusalCode::IneligibleTier);
    }

    #[test]
    fn missing_model_is_refused() {
        let mut fx = fixture();
        fx.table.harness.get_mut("opencode").unwrap().models.clear();
        let err = fx
            .plan(&env("zeus", Some("opencode")), "artemis")
            .unwrap_err();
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
        let fx = fixture();
        let err = resolve_caller(&fx.roster, &fx.table, &env("atlas", None)).unwrap_err();
        assert_eq!(err.code, RefusalCode::CallerHarnessUnset);
        assert_eq!(
            refusal("artemis", &env("zeus", None)),
            RefusalCode::CallerHarnessUnset
        );
    }

    #[test]
    fn launch_env_and_persona_env_become_an_env_prefix() {
        let fx = fixture();
        let checkout = Checkout {
            root: &fx.root,
            plugin: Some("agentheon"),
        };
        let mut h = harness(&["specialist"], &["copilot", "--agent", "{plugin}:{slug}"]);
        h.launch_env = strings(&["COPILOT_AUTO_UPDATE=false"]);
        h.persona_env = strings(&["DIR={root}/{slug}"]);
        let d = deity("argus", "specialist", None, &[]);
        assert_eq!(
            launch("copilot", &h, &d, &checkout).unwrap().argv,
            vec![
                "env".to_owned(),
                "COPILOT_AUTO_UPDATE=false".into(),
                format!("DIR={}/argus", fx.root()),
                "AGENTHEON_CALLER=argus".into(),
                "AGENTHEON_HARNESS=copilot".into(),
                "copilot".into(),
                "--agent".into(),
                "agentheon:argus".into(),
            ]
        );
        // The deity's identity comes last: a table cannot override it.
        h.launch_env = strings(&["AGENTHEON_CALLER=zeus", "AGENTHEON_HARNESS=claude"]);
        let argv = launch("copilot", &h, &d, &checkout).unwrap().argv;
        let last_caller = argv
            .iter()
            .rev()
            .find(|a| a.starts_with("AGENTHEON_CALLER="));
        let last_harness = argv
            .iter()
            .rev()
            .find(|a| a.starts_with("AGENTHEON_HARNESS="));
        assert_eq!(
            last_caller.map(String::as_str),
            Some("AGENTHEON_CALLER=argus")
        );
        assert_eq!(
            last_harness.map(String::as_str),
            Some("AGENTHEON_HARNESS=copilot")
        );
        for bad in ["not a pair", "=x", "1A=x"] {
            h.persona_env = strings(&[bad]);
            assert_eq!(
                launch("copilot", &h, &d, &checkout).unwrap_err().code,
                RefusalCode::UnsupportedLaunch,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn fill_is_one_pass_and_keeps_unknown_text() {
        let values = BTreeMap::from([("a", "{b}".to_owned()), ("b", "B".to_owned())]);
        assert_eq!(fill("x{a}y{b}", &values), "x{b}yB");
        assert_eq!(fill("{c} {} { a} {a", &values), "{c} {} { a} {a");
        assert_eq!(fill("no braces", &values), "no braces");
    }

    /// Every harness of the repository's agentheon.toml launches a specialist
    /// from the repository's own persona files: nothing is refused.
    #[test]
    fn every_repository_harness_launches_a_specialist() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .canonicalize()
            .unwrap();
        let table = LaunchTable::load(&root).unwrap();
        let roster = Roster::load(&root).unwrap();
        let artemis = roster.get("artemis").unwrap();
        let checkout = Checkout {
            root: &root,
            plugin: table.plugin.as_deref(),
        };
        let root = root.to_str().unwrap();
        // Per harness: the environment of its table, then its argv; the
        // deity's identity goes between them.
        let expected: [(&str, &[&str], &[&str]); 6] = [
            (
                "claude",
                &[],
                &["claude", "--agent", "agentheon:artemis", "-p", "--", "T"],
            ),
            (
                "codex",
                &[],
                &[
                    "codex",
                    "exec",
                    "--ephemeral",
                    "-m",
                    "gpt-6.2-sol",
                    "-c",
                    "model_instructions_file=<root>/plugins/agentheon/codex/artemis.md",
                    "--",
                    "T",
                ],
            ),
            (
                "copilot",
                &["COPILOT_AUTO_UPDATE=false"],
                &[
                    "copilot",
                    "--no-auto-update",
                    "--agent",
                    "agentheon:artemis",
                    "--prompt=T",
                ],
            ),
            (
                "grok",
                &[],
                &[
                    "grok",
                    "--agent",
                    "<root>/plugins/agentheon/grok/artemis.md",
                    "--single=T",
                ],
            ),
            (
                "hermes",
                &[],
                &["hermes", "-p", "artemis", "chat", "--oneshot", "--query=T"],
            ),
            (
                "opencode",
                &["OPENCODE_CONFIG_DIR=<root>/plugins/agentheon/opencode"],
                &[
                    "opencode",
                    "run",
                    "--standalone",
                    "--agent",
                    "artemis",
                    "--",
                    "T",
                ],
            ),
        ];
        for (id, env, argv) in expected {
            let got = launch(id, &table.harness[id], artemis, &checkout)
                .unwrap_or_else(|refusal| panic!("{id}: {refusal:?}"));
            let identity = [
                "AGENTHEON_CALLER=artemis".to_owned(),
                format!("AGENTHEON_HARNESS={id}"),
            ];
            let want: Vec<String> = std::iter::once("env".to_owned())
                .chain(env.iter().map(|a| a.replace("<root>", root)))
                .chain(identity)
                .chain(argv.iter().map(|a| a.replace("<root>", root)))
                .collect();
            assert_eq!(got.command("T"), want, "{id}");
        }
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
