// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Durable jobs: one directory per delegation, holding the job file, the
//! handoff, the result file and the markers the watchdog and `delegate_cancel`
//! leave. `delegate_wait` re-attaches to a job from its job file after a
//! bridge restart.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::clock::{Pause, Stamp};
use crate::error::Error;
use crate::verdict::Verdict;

/// The Herdr Core variables that select the core a terminal lives in. Codex
/// does not pass them to MCP servers (#102 k3), so the bridge never relies on
/// what a subprocess would inherit: it records them in the job and sets them
/// explicitly on every `hc` call. `HC_TERMINAL_ID` is the caller's terminal,
/// which `hc run` makes the deity's parent.
pub const SCOPE_VARS: &[&str] = &["HC_SESSION", "HC_SOCKET", "HC_SCOPE", "HC_TERMINAL_ID"];

/// Where a Herdr scope came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeSource {
    /// `HC_SESSION` or `HC_SOCKET` was set for the bridge.
    Explicit,
    /// Neither was set and the operator allowed `hc`'s default core.
    Default,
}

/// The Herdr Core scope of a job, applied to every `hc` call made for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HerdrScope {
    pub source: ScopeSource,
    pub env: BTreeMap<String, String>,
}

impl HerdrScope {
    /// Resolve the scope from the bridge's environment: `HC_SESSION` or
    /// `HC_SOCKET` must be set, unless `allow_default` lets `hc` pick its
    /// default core. `None` means unresolved.
    pub fn from_env(allow_default: bool) -> Option<Self> {
        let env: BTreeMap<String, String> = SCOPE_VARS
            .iter()
            .filter_map(|key| {
                std::env::var(key)
                    .ok()
                    .filter(|v| !v.is_empty())
                    .map(|v| ((*key).to_owned(), v))
            })
            .collect();
        if env.contains_key("HC_SESSION") || env.contains_key("HC_SOCKET") {
            Some(Self {
                source: ScopeSource::Explicit,
                env,
            })
        } else if allow_default {
            Some(Self {
                source: ScopeSource::Default,
                env: BTreeMap::new(),
            })
        } else {
            None
        }
    }

    /// `HC_*` variables of this process, to remove from a subprocess before
    /// the recorded scope is set.
    pub fn inherited_to_remove() -> Vec<OsString> {
        std::env::vars_os()
            .map(|(key, _)| key)
            .filter(|key| key.to_string_lossy().starts_with("HC_"))
            .collect()
    }
}

/// Lifecycle of a job file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    /// Written before `hc run`; no terminal address yet.
    Starting,
    /// The deity's terminal runs.
    Running,
    /// The outcome is final.
    Finished,
}

/// Final or current status of a delegation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Still running (`delegate_wait` timed out).
    Running,
    /// The result file holds a verdict, read before the deadline.
    Done,
    /// The deadline passed first, or the outer watchdog fired.
    DeadlineExceeded,
    /// The caller cancelled the call or the job.
    Cancelled,
    /// `hc run` failed: no deity started.
    LaunchFailed,
    /// The deity exited without exactly one verdict line.
    NoVerdict,
    /// The terminal waits on a dialog or permission prompt, never answered.
    Blocked,
    /// The bridge could not run the job.
    Failed,
}

impl Status {
    /// Whether the tool result is an error: everything but `done` and
    /// `running`. A FAIL verdict is `done`, not an error.
    pub fn is_error(self) -> bool {
        !matches!(self, Self::Done | Self::Running)
    }
}

/// The outcome of a delegation, returned by the tools and kept in the job file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub job: String,
    pub status: Status,
    /// PASS or FAIL, only with status `done`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// A verdict found after the job ended otherwise: never a success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late_verdict: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub caller: String,
    pub deity: String,
    pub harness: String,
    pub terminal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    pub result_file: PathBuf,
    pub elapsed_s: f64,
    pub deadline_s: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrun_s: Option<f64>,
    /// The verdict was read in time but reported after the deadline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_after_deadline_s: Option<f64>,
    pub watchdog_fired: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pauses: Vec<Pause>,
}

/// The job file, `<job dir>/job.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobRecord {
    pub job: String,
    pub state: JobState,
    pub caller: String,
    pub caller_harness: String,
    pub deity: String,
    pub harness: String,
    pub tier: String,
    /// Terminal name, unique per job.
    pub terminal: String,
    /// What `hc run --json` returned; every later `hc` call uses it.
    pub address: Option<String>,
    pub scope: HerdrScope,
    /// The deity's working directory.
    pub workdir: PathBuf,
    pub handoff_file: PathBuf,
    pub result_file: PathBuf,
    pub argv: Vec<String>,
    pub deadline_s: u64,
    pub grace_s: u64,
    /// Name of the clock `started_ns` and `deadline_ns` are read on.
    pub clock: String,
    pub started_ns: Stamp,
    pub deadline_ns: Stamp,
    pub started_unix_ms: u64,
    pub monitor_pid: Option<u32>,
    pub watchdog_pid: Option<u32>,
    pub outcome: Option<Outcome>,
}

impl JobRecord {
    /// Whether the deadline has passed at `now`. A clock behind the start
    /// means the host rebooted since: the job is expired.
    pub fn deadline_passed(&self, now: Stamp) -> bool {
        now < self.started_ns || now >= self.deadline_ns
    }
}

/// The directory of one job.
#[derive(Clone, Debug)]
pub struct JobDir {
    path: PathBuf,
}

impl JobDir {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn record(&self) -> PathBuf {
        self.path.join("job.json")
    }
    pub fn handoff(&self) -> PathBuf {
        self.path.join("handoff.md")
    }
    pub fn result(&self) -> PathBuf {
        self.path.join("result.md")
    }
    /// Section 2 of `team/handoff-template.md`, copied for the deity.
    pub fn verdict_template(&self) -> PathBuf {
        self.path.join("verdict-template.md")
    }
    /// Written when the bridge has cleaned up: the watchdog stands down.
    pub fn done(&self) -> PathBuf {
        self.path.join("done")
    }
    /// Written by `delegate_cancel`, so a monitor in another process sees it.
    pub fn cancel(&self) -> PathBuf {
        self.path.join("cancel")
    }
    /// Written by the watchdog when it fires.
    pub fn watchdog_marker(&self) -> PathBuf {
        self.path.join("watchdog.json")
    }
    /// The deity's screen at the end, for diagnosis only: never parsed.
    pub fn screen(&self) -> PathBuf {
        self.path.join("screen.txt")
    }

    /// Read the job file.
    pub fn load(&self) -> Result<JobRecord, Error> {
        let path = self.record();
        let text =
            std::fs::read_to_string(&path).map_err(|source| Error::io("read", &path, source))?;
        serde_json::from_str(&text).map_err(|source| Error::JobFile { path, source })
    }

    /// Write the job file atomically (temporary file, then rename).
    pub fn save(&self, record: &JobRecord) -> Result<(), Error> {
        let path = self.record();
        let text = serde_json::to_string_pretty(record).map_err(|source| Error::JobFile {
            path: path.clone(),
            source,
        })?;
        write_atomic(&path, text.as_bytes())
    }
}

/// Write a file through a temporary sibling and a rename, so a reader never
/// sees half of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).map_err(|source| Error::io("write", &tmp, source))?;
    std::fs::rename(&tmp, path).map_err(|source| Error::io("rename", path, source))
}

/// Create an empty marker file.
pub fn touch(path: &Path) -> Result<(), Error> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map(|_| ())
        .map_err(|source| Error::io("create", path, source))
}

fn random_hex6() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u64(Stamp::now().as_nanos());
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    format!("{:06x}", hasher.finish() & 0x00ff_ffff)
}

/// A new job id: seconds since the epoch and six random hex digits.
pub fn new_job_id() -> String {
    format!("{}-{}", crate::clock::unix_ms() / 1000, random_hex6())
}

/// A job id is safe to join to the state directory: 1 to 64 lowercase ASCII
/// letters, digits and `-`, starting with a letter or digit.
pub fn is_job_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Longest terminal name Herdr Core accepts (`hc run --help`).
pub const MAX_TERMINAL_NAME: usize = 32;

/// A terminal prefix is 1 to 12 of `a-z 0-9 - _`, as Herdr names allow.
pub fn is_terminal_prefix(prefix: &str) -> bool {
    !prefix.is_empty()
        && prefix.len() <= 12
        && prefix
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The terminal name of a job: `<prefix>-<slug>-<last six of the job id>`,
/// at most 32 characters, unique per job so two delegations to the same deity
/// never collide (#102 k4).
pub fn terminal_name(prefix: &str, slug: &str, job: &str) -> String {
    let suffix: String = job
        .chars()
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let budget = MAX_TERMINAL_NAME.saturating_sub(prefix.len() + suffix.len() + 2);
    let slug: String = slug.chars().take(budget).collect();
    format!("{prefix}-{slug}-{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_ids_are_path_safe() {
        let id = new_job_id();
        assert!(is_job_id(&id), "{id}");
        assert_ne!(new_job_id(), new_job_id());
        for bad in ["", "../x", "a/b", "A1", "-x", ".x", "x y", &"a".repeat(65)] {
            assert!(!is_job_id(bad), "{bad:?} accepted");
        }
    }

    #[test]
    fn terminal_names_fit_herdr() {
        let name = terminal_name("agentheon", "prometheus", "1796231654-3fa97f");
        assert_eq!(name, "agentheon-prometheus-3fa97f");
        let long = terminal_name("abcdefghijkl", "averyveryverylongdeityname", "1-abcdef");
        assert!(long.len() <= MAX_TERMINAL_NAME, "{long}");
        assert!(long.ends_with("-abcdef"));
        assert!(is_terminal_prefix("bridge96"));
        assert!(!is_terminal_prefix("Bridge"));
    }

    #[test]
    fn a_clock_behind_the_start_means_expired() {
        let dir = tempfile::tempdir().unwrap();
        let mut record = sample(dir.path());
        record.started_ns = Stamp::from_nanos(100);
        record.deadline_ns = Stamp::from_nanos(200);
        assert!(!record.deadline_passed(Stamp::from_nanos(150)));
        assert!(record.deadline_passed(Stamp::from_nanos(200)));
        assert!(record.deadline_passed(Stamp::from_nanos(50)));
    }

    #[test]
    fn job_files_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let job = JobDir::new(dir.path());
        let record = sample(dir.path());
        job.save(&record).unwrap();
        assert_eq!(job.load().unwrap(), record);
    }

    pub(crate) fn sample(dir: &Path) -> JobRecord {
        JobRecord {
            job: "1-abcdef".into(),
            state: JobState::Running,
            caller: "zeus".into(),
            caller_harness: "opencode".into(),
            deity: "artemis".into(),
            harness: "opencode".into(),
            tier: "specialist".into(),
            terminal: "agentheon-artemis-abcdef".into(),
            address: Some("t7".into()),
            scope: HerdrScope {
                source: ScopeSource::Explicit,
                env: BTreeMap::from([("HC_SESSION".into(), "test".into())]),
            },
            workdir: dir.to_path_buf(),
            handoff_file: dir.join("handoff.md"),
            result_file: dir.join("result.md"),
            argv: vec!["opencode".into()],
            deadline_s: 60,
            grace_s: 5,
            clock: crate::clock::DEADLINE_CLOCK_NAME.into(),
            started_ns: Stamp::now(),
            deadline_ns: Stamp::now().after(std::time::Duration::from_secs(60)),
            started_unix_ms: 0,
            monitor_pid: None,
            watchdog_pid: None,
            outcome: None,
        }
    }
}
