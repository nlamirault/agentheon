// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Running a delegation: start the deity, watch for its verdict with the
//! deadline checked first, and always clean up. The [`Manager`] owns the jobs
//! of this bridge and re-attaches to a job from its job file after a restart.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rustix::process::{Pid, test_kill_process};
use tokio::task::JoinHandle;

use crate::clock::{self, Stamp, secs};
use crate::error::Error;
use crate::guard::{Plan, Refusal, RefusalCode};
use crate::job::{
    HerdrScope, JobDir, JobRecord, JobState, Outcome, Status, is_job_id, new_job_id, terminal_name,
    touch, write_atomic,
};
use crate::transport::{LaunchSpec, Transport};
use crate::verdict::{self, ResultFile, Verdict};

/// How the watchdog process is started.
#[derive(Clone, Debug)]
pub struct WatchdogSpawn {
    /// This binary.
    pub exe: PathBuf,
    /// The `hc` program the watchdog calls.
    pub hc: OsString,
}

/// Knobs of the monitor loop.
#[derive(Clone, Debug)]
pub struct MonitorOptions {
    /// How often the deity's terminal is looked up with `hc get`.
    pub status_every: Duration,
    /// `None` runs no watchdog (unit tests only).
    pub watchdog: Option<WatchdogSpawn>,
}

/// Consecutive failed lookups after which the terminal counts as gone.
const LOST_AFTER: u32 = 3;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether a process is alive (a process we may not signal is alive too).
pub fn pid_alive(pid: Option<u32>) -> bool {
    let Some(pid) = pid
        .and_then(|p| i32::try_from(p).ok())
        .and_then(Pid::from_raw)
    else {
        return false;
    };
    match test_kill_process(pid) {
        Ok(()) => true,
        Err(errno) => errno == rustix::io::Errno::PERM,
    }
}

/// A job shared between its monitor and the tool calls.
#[derive(Debug)]
pub struct JobHandle {
    pub id: String,
    pub dir: JobDir,
    pub caller: String,
    pub deity: String,
    pub harness: String,
    pub terminal: String,
    pub started: Stamp,
    pub deadline_s: u64,
    /// Started by the synchronous `delegate`: stopped when its caller goes.
    pub sync: bool,
    /// Monitored by another live bridge process: read its job file.
    foreign: bool,
    cancelled: AtomicBool,
    outcome: Mutex<Option<Outcome>>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl JobHandle {
    fn from_record(record: &JobRecord, dir: JobDir, sync: bool, foreign: bool) -> Self {
        Self {
            id: record.job.clone(),
            dir,
            caller: record.caller.clone(),
            deity: record.deity.clone(),
            harness: record.harness.clone(),
            terminal: record.terminal.clone(),
            started: record.started_ns,
            deadline_s: record.deadline_s,
            sync,
            foreign,
            cancelled: AtomicBool::new(false),
            outcome: Mutex::new(None),
            task: Mutex::new(None),
        }
    }

    /// Ask the monitor to stop the deity. A marker file carries the request to
    /// a monitor in another process.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Err(error) = touch(&self.dir.cancel()) {
            tracing::warn!(%error, job = %self.id, "cancel marker not written");
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst) || self.dir.cancel().exists()
    }

    /// The final outcome, once there is one.
    pub fn outcome(&self) -> Option<Outcome> {
        if let Some(outcome) = lock(&self.outcome).clone() {
            return Some(outcome);
        }
        if self.foreign {
            return self
                .dir
                .load()
                .ok()
                .filter(|r| r.state == JobState::Finished)
                .and_then(|r| r.outcome);
        }
        None
    }

    fn set_outcome(&self, outcome: Outcome) {
        *lock(&self.outcome) = Some(outcome);
    }

    /// Time since the job started, on the deadline clock.
    pub fn elapsed(&self) -> Duration {
        Stamp::now().since(self.started)
    }
}

/// How the watch loop ended.
struct Ended {
    status: Status,
    error: Option<String>,
    verdict: Option<Verdict>,
}

impl Ended {
    fn done(verdict: Verdict) -> Self {
        Self {
            status: Status::Done,
            error: None,
            verdict: Some(verdict),
        }
    }
    fn error(status: Status, error: impl Into<String>) -> Self {
        Self {
            status,
            error: Some(error.into()),
            verdict: None,
        }
    }
}

fn save(dir: &JobDir, record: &JobRecord) {
    if let Err(error) = dir.save(record) {
        tracing::error!(%error, job = %record.job, "job file not written");
    }
}

/// Build the outcome of a job that ended as `ended`, and write it to the job
/// file. A verdict found after a job ended otherwise is `late_verdict`.
fn finish(dir: &JobDir, record: &mut JobRecord, ended: Ended) -> Outcome {
    let now = Stamp::now();
    let file_verdict = match verdict::read(&record.result_file) {
        ResultFile::Verdict(v) => Some(v),
        ResultFile::Missing | ResultFile::NoVerdict => None,
    };
    let mut outcome = Outcome {
        job: record.job.clone(),
        status: ended.status,
        verdict: None,
        late_verdict: None,
        error: ended.error,
        caller: record.caller.clone(),
        deity: record.deity.clone(),
        harness: record.harness.clone(),
        terminal: record.terminal.clone(),
        address: record.address.clone(),
        result_file: record.result_file.clone(),
        elapsed_s: secs(now.since(record.started_ns)),
        deadline_s: record.deadline_s,
        overrun_s: None,
        reported_after_deadline_s: None,
        watchdog_fired: dir.watchdog_marker().exists(),
        pauses: clock::pauses_since(record.started_ns),
    };
    if ended.status == Status::Done {
        outcome.verdict = ended.verdict;
        if record.deadline_passed(now) {
            outcome.reported_after_deadline_s = Some(secs(now.since(record.deadline_ns)));
        }
    } else {
        outcome.late_verdict = file_verdict;
    }
    if ended.status == Status::DeadlineExceeded {
        outcome.overrun_s = Some(secs(now.since(record.deadline_ns)));
    }
    record.state = JobState::Finished;
    record.outcome = Some(outcome.clone());
    save(dir, record);
    tracing::info!(job = %record.job, status = ?outcome.status, verdict = ?outcome.verdict, "job finished");
    outcome
}

/// Watch a started deity until its verdict, the deadline, a cancel, a block
/// or its exit. The deadline is checked first on every turn, before the
/// verdict: a verdict written while the bridge was stopped is late, never
/// PASS.
async fn watch<T: Transport>(
    transport: &T,
    handle: &JobHandle,
    record: &JobRecord,
    address: &str,
    options: &MonitorOptions,
) -> Ended {
    let mut last_lookup: Option<Stamp> = None;
    let mut failed_lookups = 0;
    let mut exited: Option<Option<i64>> = None;
    loop {
        let now = Stamp::now();
        if record.deadline_passed(now) {
            return Ended::error(
                Status::DeadlineExceeded,
                format!(
                    "deadline of {} s passed {} s ago",
                    record.deadline_s,
                    secs(now.since(record.deadline_ns))
                ),
            );
        }
        if handle.dir.watchdog_marker().exists() {
            return Ended::error(
                Status::DeadlineExceeded,
                "the outer watchdog fired before the bridge saw the deadline",
            );
        }
        if handle.is_cancelled() {
            return Ended::error(Status::Cancelled, "the caller cancelled the delegation");
        }
        if let ResultFile::Verdict(v) = verdict::read(&record.result_file) {
            return Ended::done(v);
        }
        if let Some(code) = exited {
            let code = code.map_or_else(|| "unknown".to_owned(), |c| c.to_string());
            return Ended::error(
                Status::NoVerdict,
                format!(
                    "the deity exited (code {code}) without exactly one verdict line in {}",
                    record.result_file.display()
                ),
            );
        }
        if last_lookup.is_none_or(|t| now.since(t) >= options.status_every) {
            last_lookup = Some(now);
            match transport.get(&record.scope, address).await {
                Ok(view) if view.is_blocked() => {
                    return Ended::error(
                        Status::Blocked,
                        "the deity's terminal waits on a dialog or a permission prompt; the bridge never answers one",
                    );
                }
                Ok(view) => {
                    failed_lookups = 0;
                    if view.is_finished() {
                        // Run the ordered checks once more: a verdict written
                        // just before the exit counts, if still in time.
                        exited = Some(view.exit_code);
                        continue;
                    }
                }
                Err(error) => {
                    failed_lookups += 1;
                    tracing::warn!(%error, job = %record.job, failed_lookups, "terminal lookup failed");
                    if failed_lookups >= LOST_AFTER {
                        return Ended::error(
                            Status::Failed,
                            format!("the deity's terminal {address} is gone: {error}"),
                        );
                    }
                }
            }
        }
        clock::tick(record.deadline_ns.since(Stamp::now())).await;
    }
}

/// Start the outer watchdog in a process group of its own, so stopping the
/// bridge (`kill -STOP`) or its group does not stop it. All three streams are
/// closed: the bridge's stdout is the MCP stream.
fn spawn_watchdog(
    spawn: &WatchdogSpawn,
    dir: &JobDir,
    record: &JobRecord,
    address: &str,
) -> Result<std::process::Child, Error> {
    let mut cmd = std::process::Command::new(&spawn.exe);
    cmd.arg("watchdog")
        .arg("--job-dir")
        .arg(dir.path())
        .arg("--terminal")
        .arg(address)
        .arg("--deadline-ns")
        .arg(record.deadline_ns.as_nanos().to_string())
        .arg("--grace")
        .arg(record.grace_s.to_string())
        .arg("--hc")
        .arg(&spawn.hc)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    for key in HerdrScope::inherited_to_remove() {
        cmd.env_remove(key);
    }
    cmd.envs(&record.scope.env);
    cmd.spawn().map_err(|source| Error::Spawn {
        program: spawn.exe.display().to_string(),
        source,
    })
}

/// Reap the watchdog once the done marker is written; it exits within a tick.
async fn reap(child: Option<std::process::Child>) {
    let Some(mut child) = child else { return };
    let started = Stamp::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if Stamp::now().since(started) > Duration::from_secs(3) => {
                // It saw no done marker: end it, the job is cleaned up.
                if let Err(error) = child.kill() {
                    tracing::warn!(%error, "watchdog not stopped");
                }
                let _ = child.wait();
                return;
            }
            Ok(None) => clock::tick(Duration::from_millis(100)).await,
        }
    }
}

/// Run one job to its outcome: launch (or re-attach), watch, clean up.
pub async fn monitor<T: Transport>(
    transport: &T,
    handle: &JobHandle,
    mut record: JobRecord,
    options: &MonitorOptions,
    resumed: bool,
) -> Outcome {
    let dir = &handle.dir;
    record.monitor_pid = Some(std::process::id());
    save(dir, &record);

    if record.address.is_none() {
        if resumed {
            // The previous bridge stopped between the job file and the
            // answer of `hc run`: find the terminal by its per-job name.
            match transport.get(&record.scope, &record.terminal).await {
                Ok(view) if view.address.is_some() => {
                    record.address = view.address;
                    record.state = JobState::Running;
                    save(dir, &record);
                }
                _ => {
                    let error = format!(
                        "the bridge stopped while starting this job, and no terminal named {} exists",
                        record.terminal
                    );
                    return finish(dir, &mut record, Ended::error(Status::Failed, error));
                }
            }
        } else {
            if handle.is_cancelled() {
                let ended = Ended::error(Status::Cancelled, "cancelled before the deity started");
                return finish(dir, &mut record, ended);
            }
            if record.deadline_passed(Stamp::now()) {
                let ended = Ended::error(
                    Status::DeadlineExceeded,
                    "the deadline passed before the deity started",
                );
                return finish(dir, &mut record, ended);
            }
            let spec = LaunchSpec {
                name: &record.terminal,
                cwd: &record.workdir,
                argv: &record.argv,
                scope: &record.scope,
            };
            match transport.launch(spec).await {
                Ok(address) => {
                    tracing::info!(job = %record.job, %address, terminal = %record.terminal, "deity started");
                    record.address = Some(address);
                    record.state = JobState::Running;
                    save(dir, &record);
                }
                Err(error) => {
                    // Never clean up after a launch this job did not make: the
                    // name may belong to another job's terminal.
                    let ended = Ended::error(Status::LaunchFailed, error.to_string());
                    return finish(dir, &mut record, ended);
                }
            }
        }
    }
    let Some(address) = record.address.clone() else {
        return finish(
            dir,
            &mut record,
            Ended::error(Status::Failed, "no terminal address"),
        );
    };

    let mut watchdog = None;
    if let Some(spawn) = &options.watchdog
        && !pid_alive(record.watchdog_pid)
    {
        match spawn_watchdog(spawn, dir, &record, &address) {
            Ok(child) => {
                record.watchdog_pid = Some(child.id());
                save(dir, &record);
                watchdog = Some(child);
            }
            Err(error) => tracing::error!(%error, job = %record.job, "watchdog not started"),
        }
    }

    let ended = watch(transport, handle, &record, &address, options).await;

    transport
        .save_screen(&record.scope, &address, &dir.screen())
        .await;
    transport.stop(&record.scope, &address).await;
    if let Err(error) = touch(&dir.done()) {
        tracing::warn!(%error, job = %record.job, "done marker not written");
    }
    reap(watchdog).await;
    finish(dir, &mut record, ended)
}

/// Where the deities run and the jobs are kept.
#[derive(Clone, Debug)]
pub struct Workspace {
    /// The deity's working directory.
    pub workdir: PathBuf,
    /// One directory per job under it.
    pub state_dir: PathBuf,
}

impl Workspace {
    /// The workspace of a bridge. `workdir` is the one asked for
    /// (`--workdir`, else `AGENTHEON_WORKDIR`); without it, the current
    /// directory `cwd`, unless it lies inside `plugin_root`, the installed
    /// plugin an Agent Plugins client started the bridge from: that copy is
    /// no project, so there is no workspace. The jobs go to `state_dir`, else
    /// to `<workdir>/.agentheon/jobs`.
    pub fn resolve(
        workdir: Option<PathBuf>,
        cwd: PathBuf,
        plugin_root: Option<&Path>,
        state_dir: Option<PathBuf>,
    ) -> Option<Self> {
        let workdir = match workdir {
            Some(dir) => dir,
            None if plugin_root.is_some_and(|root| is_inside(&cwd, root)) => return None,
            None => cwd,
        };
        let state_dir = state_dir.unwrap_or_else(|| workdir.join(".agentheon").join("jobs"));
        Some(Self { workdir, state_dir })
    }
}

/// Whether `path` is `base` or lies under it, symbolic links resolved when
/// both exist.
fn is_inside(path: &Path, base: &Path) -> bool {
    match (path.canonicalize(), base.canonicalize()) {
        (Ok(path), Ok(base)) => path.starts_with(base),
        _ => path.starts_with(base),
    }
}

/// Why a bridge has no [`Workspace`]: started by an Agent Plugins client,
/// which runs a plugin's server in the installed plugin copy.
pub const WORKDIR_UNRESOLVED: &str = "no working directory for the deities: the bridge was started inside an installed plugin \
     (PLUGIN_ROOT), which is not a project; pass --workdir or set AGENTHEON_WORKDIR in the bridge's environment";

/// Where the manager keeps jobs and how it runs them.
#[derive(Clone, Debug)]
pub struct ManagerSettings {
    /// `None`: no working directory resolved; every start and every job
    /// lookup is refused.
    pub workspace: Option<Workspace>,
    pub terminal_prefix: String,
    pub grace: Duration,
    /// `None`: no Herdr scope resolved; every start is refused.
    pub scope: Option<HerdrScope>,
    pub monitor: MonitorOptions,
}

/// Why a job did not start.
#[derive(Debug)]
pub enum StartError {
    Refused(Refusal),
    Failed(Error),
}

/// A job found by id.
#[derive(Debug)]
pub enum Attached {
    Live(Arc<JobHandle>),
    Finished(Box<Outcome>),
}

/// The jobs of this bridge.
pub struct Manager<T: Transport> {
    transport: Arc<T>,
    settings: Arc<ManagerSettings>,
    jobs: Mutex<HashMap<String, Arc<JobHandle>>>,
}

fn display_path(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// The task given to the deity: where the handoff is, where the result goes.
fn prompt(record: &JobRecord, name: &str, verdict_template: &Path) -> String {
    let handoff = display_path(&record.handoff_file, &record.workdir);
    let result = display_path(&record.result_file, &record.workdir);
    let verdict = display_path(verdict_template, &record.workdir);
    format!(
        "You are {name}. {caller} delegated work to you through the Agentheon bridge. \
         Read the work handoff in {handoff} and do what it asks. \
         When you are done, write your report to {result}, following the verdict format in {verdict}: \
         it must hold exactly one verdict line, either `# Verdict: PASS` or `# Verdict: FAIL`, never both. \
         Do not wait for answers: if you cannot finish, write `# Verdict: FAIL` with the reason. Then stop.",
        caller = record.caller,
    )
}

impl<T: Transport> Manager<T> {
    pub fn new(transport: T, settings: ManagerSettings) -> Self {
        Self {
            transport: Arc::new(transport),
            settings: Arc::new(settings),
            jobs: Mutex::new(HashMap::new()),
        }
    }

    pub fn settings(&self) -> &ManagerSettings {
        &self.settings
    }

    fn spawn_monitor(&self, handle: &Arc<JobHandle>, record: JobRecord, resumed: bool) {
        let transport = Arc::clone(&self.transport);
        let settings = Arc::clone(&self.settings);
        let job = Arc::clone(handle);
        let task = tokio::spawn(async move {
            let outcome = monitor(&*transport, &job, record, &settings.monitor, resumed).await;
            job.set_outcome(outcome);
        });
        *lock(&handle.task) = Some(task);
    }

    /// Create a job for a planned delegation and start its monitor. The job
    /// directory gets the handoff and `verdict_template`, section 2 of
    /// `team/handoff-template.md`. Nothing runs when this returns an error.
    pub fn start(
        &self,
        plan: &Plan,
        handoff: &str,
        verdict_template: &str,
        deadline: Duration,
        sync: bool,
    ) -> Result<Arc<JobHandle>, StartError> {
        let settings = &self.settings;
        let Some(scope) = settings.scope.clone() else {
            return Err(StartError::Refused(Refusal::new(
                RefusalCode::HerdrScopeUnresolved,
                "no Herdr Core scope: set HC_SESSION or HC_SOCKET in the bridge's environment \
                 (Codex does not pass them to MCP servers), or start it with --allow-default-herdr-scope",
            )));
        };
        let Some(workspace) = &settings.workspace else {
            return Err(StartError::Refused(workdir_unresolved()));
        };
        std::fs::create_dir_all(&workspace.state_dir).map_err(|source| {
            StartError::Failed(Error::io("create", &workspace.state_dir, source))
        })?;
        let (id, dir) = create_job_dir(&workspace.state_dir).map_err(StartError::Failed)?;
        std::fs::write(dir.handoff(), handoff)
            .map_err(|source| StartError::Failed(Error::io("write", dir.handoff(), source)))?;
        std::fs::write(dir.verdict_template(), verdict_template).map_err(|source| {
            StartError::Failed(Error::io("write", dir.verdict_template(), source))
        })?;
        let started = Stamp::now();
        let mut record = JobRecord {
            job: id.clone(),
            state: JobState::Starting,
            caller: plan.caller.slug.clone(),
            caller_harness: plan.caller.harness.clone(),
            deity: plan.deity.slug.clone(),
            harness: plan.harness.clone(),
            tier: plan.deity.tier.clone(),
            terminal: terminal_name(&settings.terminal_prefix, &plan.deity.slug, &id),
            address: None,
            scope,
            workdir: workspace.workdir.clone(),
            handoff_file: dir.handoff(),
            result_file: dir.result(),
            argv: Vec::new(),
            deadline_s: deadline.as_secs(),
            grace_s: settings.grace.as_secs(),
            clock: clock::DEADLINE_CLOCK_NAME.to_owned(),
            started_ns: started,
            deadline_ns: started.after(deadline),
            started_unix_ms: clock::unix_ms(),
            monitor_pid: Some(std::process::id()),
            watchdog_pid: None,
            outcome: None,
        };
        // The harness's `task` argv hands the prompt over as one argument.
        record.argv =
            plan.launch
                .command(&prompt(&record, &plan.deity.name, &dir.verdict_template()));
        dir.save(&record).map_err(StartError::Failed)?;
        tracing::info!(job = %id, caller = %record.caller, deity = %record.deity, harness = %record.harness, "job created");
        let handle = Arc::new(JobHandle::from_record(&record, dir, sync, false));
        lock(&self.jobs).insert(id, Arc::clone(&handle));
        self.spawn_monitor(&handle, record, false);
        Ok(handle)
    }

    /// Find a job by id for `caller`: from memory, or from its job file after
    /// a bridge restart. A running job found on disk with no live monitor is
    /// adopted: this bridge watches it from where the job file left it.
    pub fn attach(&self, id: &str, caller: &str) -> Result<Attached, Refusal> {
        if !is_job_id(id) {
            return Err(Refusal::new(
                RefusalCode::InvalidArguments,
                format!("{id:?} is not a job id"),
            ));
        }
        let mut jobs = lock(&self.jobs);
        if let Some(handle) = jobs.get(id) {
            if handle.caller != caller {
                return Err(not_yours(id));
            }
            return Ok(Attached::Live(Arc::clone(handle)));
        }
        let Some(workspace) = &self.settings.workspace else {
            return Err(workdir_unresolved());
        };
        let dir = JobDir::new(workspace.state_dir.join(id));
        if !dir.record().is_file() {
            return Err(Refusal::new(
                RefusalCode::UnknownJob,
                format!("no job {id} under {}", workspace.state_dir.display()),
            ));
        }
        let record = dir
            .load()
            .map_err(|error| Refusal::new(RefusalCode::UnknownJob, error.to_string()))?;
        if record.caller != caller {
            return Err(not_yours(id));
        }
        if record.state == JobState::Finished {
            let outcome = record.outcome.clone().unwrap_or_else(|| {
                let mut record = record.clone();
                finish(
                    &dir,
                    &mut record,
                    Ended::error(Status::Failed, "finished job without an outcome"),
                )
            });
            return Ok(Attached::Finished(Box::new(outcome)));
        }
        let ours = std::process::id();
        let foreign =
            record.monitor_pid.is_some_and(|p| p != ours) && pid_alive(record.monitor_pid);
        let handle = Arc::new(JobHandle::from_record(&record, dir, false, foreign));
        jobs.insert(id.to_owned(), Arc::clone(&handle));
        drop(jobs);
        if foreign {
            tracing::info!(job = %id, pid = ?record.monitor_pid, "job monitored by another bridge");
        } else {
            tracing::info!(job = %id, "re-attached to job");
            self.spawn_monitor(&handle, record, true);
        }
        Ok(Attached::Live(handle))
    }

    /// When the caller goes away: stop the synchronous jobs, which nobody can
    /// collect any more, and wait for their cleanup. Started jobs keep running
    /// under their watchdog; `delegate_wait` re-attaches to them.
    pub async fn shutdown(&self, timeout: Duration) {
        let sync: Vec<_> = lock(&self.jobs)
            .values()
            .filter(|h| h.sync && h.outcome().is_none())
            .cloned()
            .collect();
        for handle in &sync {
            handle.cancel();
        }
        let started = Stamp::now();
        while !sync.iter().all(|h| h.outcome().is_some()) {
            let left = timeout.saturating_sub(Stamp::now().since(started));
            if left.is_zero() {
                tracing::warn!("shutdown: some jobs did not finish their cleanup");
                return;
            }
            clock::tick(left).await;
        }
    }
}

fn workdir_unresolved() -> Refusal {
    Refusal::new(RefusalCode::WorkdirUnresolved, WORKDIR_UNRESOLVED)
}

fn not_yours(id: &str) -> Refusal {
    Refusal::new(
        RefusalCode::NotYourJob,
        format!("job {id} was started by another caller"),
    )
}

fn create_job_dir(state_dir: &Path) -> Result<(String, JobDir), Error> {
    let gitignore = state_dir.join(".gitignore");
    if !gitignore.exists() {
        write_atomic(
            &gitignore,
            b"# Created by agentheon-bridge: job state, never committed.\n*\n",
        )?;
    }
    let mut last = None;
    for _ in 0..5 {
        let id = new_job_id();
        let path = state_dir.join(&id);
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok((id, JobDir::new(path))),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => last = Some(error),
            Err(source) => return Err(Error::io("create", path, source)),
        }
    }
    Err(Error::io(
        "create",
        state_dir,
        last.unwrap_or_else(|| std::io::Error::other("no free job id")),
    ))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::guard::{Caller, Launch};
    use crate::job::ScopeSource;
    use crate::roster::Deity;
    use crate::transport::{AgentStatus, TerminalView, TransportError};

    #[derive(Default)]
    struct Fake {
        fail_launch: bool,
        view: Mutex<TerminalView>,
        launches: Mutex<Vec<(String, Vec<String>)>>,
        stops: Mutex<Vec<String>>,
        next: Mutex<u32>,
    }

    impl Transport for Arc<Fake> {
        async fn launch(&self, spec: LaunchSpec<'_>) -> Result<String, TransportError> {
            if self.fail_launch {
                return Err(TransportError::Failed {
                    command: "hc run".into(),
                    detail: "name_taken".into(),
                });
            }
            lock(&self.launches).push((spec.name.to_owned(), spec.argv.to_vec()));
            let mut next = lock(&self.next);
            *next += 1;
            Ok(format!("t{next}"))
        }
        async fn get(&self, _: &HerdrScope, _: &str) -> Result<TerminalView, TransportError> {
            Ok(lock(&self.view).clone())
        }
        async fn save_screen(&self, _: &HerdrScope, _: &str, _: &Path) {}
        async fn stop(&self, _: &HerdrScope, address: &str) {
            lock(&self.stops).push(address.to_owned());
        }
    }

    fn live() -> TerminalView {
        TerminalView {
            address: Some("t7".into()),
            state: "live".into(),
            status: None,
            exit_code: None,
        }
    }

    fn options() -> MonitorOptions {
        MonitorOptions {
            status_every: Duration::ZERO,
            watchdog: None,
        }
    }

    fn running(dir: &Path, deadline_in: Duration) -> (JobHandle, JobRecord) {
        let job = JobDir::new(dir);
        let started = Stamp::now();
        let record = JobRecord {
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
                env: BTreeMap::new(),
            },
            workdir: dir.to_path_buf(),
            handoff_file: job.handoff(),
            result_file: job.result(),
            argv: vec!["opencode".into()],
            deadline_s: deadline_in.as_secs(),
            grace_s: 1,
            clock: clock::DEADLINE_CLOCK_NAME.into(),
            started_ns: started.before(Duration::from_secs(10)),
            deadline_ns: started.after(deadline_in),
            started_unix_ms: 0,
            monitor_pid: None,
            watchdog_pid: None,
            outcome: None,
        };
        (JobHandle::from_record(&record, job, false, false), record)
    }

    async fn run(fake: &Arc<Fake>, handle: &JobHandle, record: JobRecord) -> Outcome {
        tokio::time::timeout(
            Duration::from_secs(20),
            monitor(fake, handle, record, &options(), true),
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn a_verdict_in_time_is_done() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let (handle, record) = running(dir.path(), Duration::from_secs(60));
        std::fs::write(&record.result_file, "# Verdict: PASS\n").unwrap();
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.status, Status::Done);
        assert_eq!(outcome.verdict, Some(Verdict::Pass));
        assert_eq!(*lock(&fake.stops), vec!["t7"]);
        assert!(handle.dir.done().exists());
        assert_eq!(handle.dir.load().unwrap().state, JobState::Finished);
    }

    #[tokio::test]
    async fn a_fail_verdict_is_done_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let (handle, record) = running(dir.path(), Duration::from_secs(60));
        std::fs::write(&record.result_file, "# Verdict: FAIL\n").unwrap();
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.verdict, Some(Verdict::Fail));
        assert!(!outcome.status.is_error());
    }

    #[tokio::test]
    async fn the_deadline_is_checked_before_the_verdict() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let (handle, mut record) = running(dir.path(), Duration::from_secs(60));
        // The verdict landed while the bridge was stopped past its deadline.
        record.deadline_ns = Stamp::now().before(Duration::from_secs(2));
        std::fs::write(&record.result_file, "# Verdict: PASS\n").unwrap();
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.status, Status::DeadlineExceeded);
        assert_eq!(outcome.verdict, None);
        assert_eq!(outcome.late_verdict, Some(Verdict::Pass));
        assert!(outcome.overrun_s.unwrap() >= 2.0);
        assert!(outcome.status.is_error());
        assert_eq!(*lock(&fake.stops), vec!["t7"]);
    }

    #[tokio::test]
    async fn a_deadline_passing_while_waiting_ends_the_job() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let (handle, mut record) = running(dir.path(), Duration::from_secs(60));
        record.started_ns = Stamp::now();
        record.deadline_ns = Stamp::now().after(Duration::from_secs(1));
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.status, Status::DeadlineExceeded);
        assert_eq!(outcome.late_verdict, None);
    }

    #[tokio::test]
    async fn the_watchdog_marker_reports_deadline_exceeded() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let (handle, record) = running(dir.path(), Duration::from_secs(60));
        std::fs::write(handle.dir.watchdog_marker(), "{}").unwrap();
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.status, Status::DeadlineExceeded);
        assert!(outcome.watchdog_fired);
    }

    #[tokio::test]
    async fn an_exit_without_verdict_is_no_verdict() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = TerminalView {
            state: "finished".into(),
            exit_code: Some(1),
            ..live()
        };
        let (handle, record) = running(dir.path(), Duration::from_secs(60));
        std::fs::write(&record.result_file, "# Verdict: PASS ✅ | FAIL ❌\n").unwrap();
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.status, Status::NoVerdict);
        assert!(outcome.error.unwrap().contains("code 1"));
    }

    #[tokio::test]
    async fn a_blocked_terminal_is_never_answered() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = TerminalView {
            status: Some(AgentStatus {
                state: "blocked".into(),
                kind: Some("permission".into()),
            }),
            ..live()
        };
        let (handle, record) = running(dir.path(), Duration::from_secs(60));
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.status, Status::Blocked);
        assert_eq!(*lock(&fake.stops), vec!["t7"]);
    }

    #[tokio::test]
    async fn a_cancel_stops_the_deity() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let (handle, record) = running(dir.path(), Duration::from_secs(60));
        handle.cancel();
        let outcome = run(&fake, &handle, record).await;
        assert_eq!(outcome.status, Status::Cancelled);
        assert_eq!(*lock(&fake.stops), vec!["t7"]);
    }

    fn settings(dir: &Path) -> ManagerSettings {
        ManagerSettings {
            workspace: Some(Workspace {
                workdir: dir.to_path_buf(),
                state_dir: dir.join(".agentheon").join("jobs"),
            }),
            terminal_prefix: "agentheon".into(),
            grace: Duration::from_secs(1),
            scope: Some(HerdrScope {
                source: ScopeSource::Explicit,
                env: BTreeMap::from([("HC_SESSION".into(), "test".into())]),
            }),
            monitor: options(),
        }
    }

    const VERDICT: &str = "# Verdict: PASS ✅   |   FAIL ❌\n";

    fn plan() -> Plan {
        Plan {
            caller: Caller {
                slug: "zeus".into(),
                harness: "claude".into(),
            },
            deity: Deity {
                slug: "artemis".into(),
                name: "Artemis".into(),
                tier: "specialist".into(),
                harness: Some("opencode".into()),
                model: None,
                handoffs: vec![],
                capabilities: vec!["read".into()],
            },
            harness: "opencode".into(),
            launch: Launch {
                argv: vec![
                    "opencode".into(),
                    "run".into(),
                    "--agent".into(),
                    "artemis".into(),
                ],
                task: vec!["--".into(), "{task}".into()],
                persona: None,
            },
        }
    }

    async fn wait_outcome(handle: &JobHandle) -> Outcome {
        for _ in 0..100 {
            if let Some(outcome) = handle.outcome() {
                return outcome;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no outcome for {}", handle.id);
    }

    #[tokio::test]
    async fn two_jobs_to_one_deity_get_their_own_terminals() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let manager = Manager::new(Arc::clone(&fake), settings(dir.path()));
        let a = manager
            .start(
                &plan(),
                "# Handoff\n",
                VERDICT,
                Duration::from_secs(60),
                false,
            )
            .unwrap();
        let b = manager
            .start(
                &plan(),
                "# Handoff\n",
                VERDICT,
                Duration::from_secs(60),
                false,
            )
            .unwrap();
        assert_ne!(a.id, b.id);
        assert_ne!(a.terminal, b.terminal);
        std::fs::write(a.dir.result(), "# Verdict: PASS\n").unwrap();
        std::fs::write(b.dir.result(), "# Verdict: FAIL\n").unwrap();
        assert_eq!(wait_outcome(&a).await.verdict, Some(Verdict::Pass));
        assert_eq!(wait_outcome(&b).await.verdict, Some(Verdict::Fail));
        let launches = lock(&fake.launches).clone();
        assert_eq!(launches.len(), 2);
        assert_ne!(launches[0].0, launches[1].0);
        let argv = &launches[0].1;
        assert_eq!(argv[..5], ["opencode", "run", "--agent", "artemis", "--"]);
        assert_eq!(argv.len(), 6, "the prompt is one argument: {argv:?}");
        let prompt = &argv[5];
        assert!(prompt.starts_with("You are Artemis."), "{prompt}");
        assert!(prompt.contains(".agentheon/jobs/"), "{prompt}");
        assert!(prompt.contains("result.md"), "{prompt}");
        assert!(prompt.contains("verdict-template.md"), "{prompt}");
        assert_eq!(
            std::fs::read_to_string(a.dir.verdict_template()).unwrap(),
            VERDICT
        );
        let mut stops = lock(&fake.stops).clone();
        stops.sort();
        assert_eq!(stops, vec!["t1", "t2"]);
        assert_eq!(
            std::fs::read_to_string(a.dir.handoff()).unwrap(),
            "# Handoff\n"
        );
    }

    #[tokio::test]
    async fn a_failed_launch_is_reported_and_nothing_is_cleaned_up() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake {
            fail_launch: true,
            ..Fake::default()
        });
        let manager = Manager::new(Arc::clone(&fake), settings(dir.path()));
        let job = manager
            .start(
                &plan(),
                "# Handoff\n",
                VERDICT,
                Duration::from_secs(60),
                false,
            )
            .unwrap();
        let outcome = wait_outcome(&job).await;
        assert_eq!(outcome.status, Status::LaunchFailed);
        assert!(outcome.error.unwrap().contains("name_taken"));
        assert!(lock(&fake.stops).is_empty());
    }

    #[tokio::test]
    async fn no_scope_no_start() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        let mut settings = settings(dir.path());
        settings.scope = None;
        let manager = Manager::new(Arc::clone(&fake), settings);
        let err = manager
            .start(
                &plan(),
                "# Handoff\n",
                VERDICT,
                Duration::from_secs(60),
                false,
            )
            .unwrap_err();
        assert!(
            matches!(err, StartError::Refused(r) if r.code == RefusalCode::HerdrScopeUnresolved)
        );
        assert!(lock(&fake.launches).is_empty());
    }

    #[test]
    fn a_bridge_started_inside_a_plugin_has_no_workspace_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = dir.path().join("plugin");
        let project = dir.path().join("project");
        std::fs::create_dir_all(plugin.join("sub")).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        // Started in the plugin copy, nothing asked for: none.
        assert!(Workspace::resolve(None, plugin.clone(), Some(&plugin), None).is_none());
        assert!(Workspace::resolve(None, plugin.join("sub"), Some(&plugin), None).is_none());
        // Asked for, or started elsewhere: there is one.
        let asked =
            Workspace::resolve(Some(project.clone()), plugin.clone(), Some(&plugin), None).unwrap();
        assert_eq!(asked.workdir, project);
        assert_eq!(asked.state_dir, project.join(".agentheon").join("jobs"));
        let here = Workspace::resolve(None, project.clone(), Some(&plugin), None).unwrap();
        assert_eq!(here.workdir, project);
        let plain =
            Workspace::resolve(None, project.clone(), None, Some(dir.path().join("s"))).unwrap();
        assert_eq!(plain.state_dir, dir.path().join("s"));
    }

    #[tokio::test]
    async fn no_workspace_no_start_and_no_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        let mut settings = settings(dir.path());
        settings.workspace = None;
        let manager = Manager::new(Arc::clone(&fake), settings);
        let err = manager
            .start(
                &plan(),
                "# Handoff\n",
                VERDICT,
                Duration::from_secs(60),
                false,
            )
            .unwrap_err();
        assert!(matches!(err, StartError::Refused(r) if r.code == RefusalCode::WorkdirUnresolved));
        assert_eq!(
            manager.attach("1-000000", "zeus").unwrap_err().code,
            RefusalCode::WorkdirUnresolved
        );
        assert!(lock(&fake.launches).is_empty());
        assert!(!dir.path().join(".agentheon").exists());
    }

    #[tokio::test]
    async fn wait_reattaches_to_a_job_file_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        *lock(&fake.view) = live();
        let settings = settings(dir.path());
        // A job left running by a bridge that is gone.
        let job_dir = settings
            .workspace
            .as_ref()
            .unwrap()
            .state_dir
            .join("1796231654-3fa97f");
        std::fs::create_dir_all(&job_dir).unwrap();
        let (_, mut record) = running(&job_dir, Duration::from_secs(60));
        record.job = "1796231654-3fa97f".into();
        record.address = Some("t9".into());
        record.monitor_pid = Some(u32::MAX);
        JobDir::new(&job_dir).save(&record).unwrap();
        std::fs::write(&record.result_file, "# Verdict: PASS\n").unwrap();

        let manager = Manager::new(Arc::clone(&fake), settings);
        assert_eq!(
            manager
                .attach("1796231654-3fa97f", "hera")
                .unwrap_err()
                .code,
            RefusalCode::NotYourJob
        );
        assert_eq!(
            manager.attach("1-000000", "zeus").unwrap_err().code,
            RefusalCode::UnknownJob
        );
        assert_eq!(
            manager.attach("../etc", "zeus").unwrap_err().code,
            RefusalCode::InvalidArguments
        );
        let Attached::Live(handle) = manager.attach("1796231654-3fa97f", "zeus").unwrap() else {
            panic!("expected a live job");
        };
        let outcome = wait_outcome(&handle).await;
        assert_eq!(outcome.status, Status::Done);
        assert_eq!(outcome.verdict, Some(Verdict::Pass));
        assert_eq!(*lock(&fake.stops), vec!["t9"]);
        assert!(
            lock(&fake.launches).is_empty(),
            "a re-attach never launches again"
        );

        // Once finished, the job file answers.
        let manager = Manager::new(Arc::clone(&fake), self::settings(dir.path()));
        let Attached::Finished(outcome) = manager.attach("1796231654-3fa97f", "zeus").unwrap()
        else {
            panic!("expected a finished job");
        };
        assert_eq!(outcome.verdict, Some(Verdict::Pass));
    }

    #[test]
    fn our_own_pid_is_alive_and_a_bogus_one_is_not() {
        assert!(pid_alive(Some(std::process::id())));
        assert!(!pid_alive(None));
        assert!(!pid_alive(Some(u32::MAX)));
    }
}
