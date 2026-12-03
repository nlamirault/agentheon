// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The stdio MCP server `agentheon` and its four tools (ADR-0007, Delegation):
//!
//! - `delegate(deity, handoff)`: synchronous, with `notifications/progress`
//!   for the caller's `progressToken`; `notifications/cancelled` stops the
//!   deity.
//! - `delegate_start(deity, handoff)`: returns a job id at once.
//! - `delegate_wait(job, timeout)`: at most `timeout` seconds, then `running`
//!   or the final outcome; re-attaches to a job after a bridge restart.
//! - `delegate_cancel(job)`: stops the job.
//!
//! Refusals and failures are tool results with `isError`, never protocol
//! errors, so the calling model reads them. A FAIL verdict is not an error.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, JsonObject,
    ListToolsResult, PaginatedRequestParams, ProgressNotificationParam, ProgressToken,
    ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, Peer, RoleServer, ServerHandler};
use serde_json::{Value, json};

use crate::clock::{self, Stamp, secs};
use crate::config::LaunchTable;
use crate::guard::{self, CallerEnv, Plan, Refusal, RefusalCode};
use crate::job::Outcome;
use crate::roster::Roster;
use crate::runner::{Attached, JobHandle, Manager, StartError};
use crate::template::HandoffTemplate;
use crate::transport::Transport;

/// Longest `delegate_wait` accepted, in seconds.
pub const MAX_WAIT_S: f64 = 600.0;
/// `delegate_wait` timeout when none is given: below Codex's 60 s tool
/// timeout (#102 k3).
pub const DEFAULT_WAIT_S: f64 = 50.0;
/// How long a cancel waits for the deity to be stopped and cleaned up.
const SETTLE: Duration = Duration::from_secs(60);

/// Server-wide settings.
#[derive(Clone, Debug)]
pub struct ServeSettings {
    /// The agentheon checkout: `agents/`, `agentheon.toml`. `None`: neither
    /// `--root` nor `AGENTHEON_ROOT` named one; every delegation is refused.
    pub root: Option<PathBuf>,
    pub default_deadline: Duration,
    pub max_deadline: Duration,
    /// Zero sends no progress.
    pub progress_every: Duration,
    /// The caller, from the server's environment.
    pub caller: CallerEnv,
}

/// A call that passed every check.
struct Prepared<'a> {
    plan: Plan,
    handoff: &'a str,
    template: HandoffTemplate,
    deadline: Duration,
}

/// The `agentheon` MCP server.
pub struct Bridge<T: Transport> {
    settings: ServeSettings,
    manager: Arc<Manager<T>>,
}

/// What a tool call answers.
enum Reply {
    Outcome(Box<Outcome>),
    Running(Value),
    Refused(Refusal),
    Failed(String),
}

impl Reply {
    fn into_result(self) -> CallToolResult {
        match self {
            Self::Outcome(outcome) => match serde_json::to_value(&*outcome) {
                Ok(value) if outcome.status.is_error() => CallToolResult::structured_error(value),
                Ok(value) => CallToolResult::structured(value),
                Err(error) => {
                    Self::Failed(format!("outcome not serializable: {error}")).into_result()
                }
            },
            Self::Running(value) => CallToolResult::structured(value),
            Self::Refused(refusal) => CallToolResult::structured_error(json!({
                "status": "refused",
                "code": refusal.code,
                "error": refusal.error,
            })),
            Self::Failed(error) => {
                CallToolResult::structured_error(json!({ "status": "failed", "error": error }))
            }
        }
    }
}

impl From<StartError> for Reply {
    fn from(error: StartError) -> Self {
        match error {
            StartError::Refused(refusal) => Self::Refused(refusal),
            StartError::Failed(error) => Self::Failed(error.to_string()),
        }
    }
}

fn running(handle: &JobHandle) -> Reply {
    Reply::Running(json!({
        "job": handle.id,
        "status": "running",
        "deity": handle.deity,
        "harness": handle.harness,
        "terminal": handle.terminal,
        "elapsed_s": secs(handle.elapsed()),
        "deadline_s": handle.deadline_s,
    }))
}

fn invalid(error: impl Into<String>) -> Reply {
    Reply::Refused(Refusal::new(RefusalCode::InvalidArguments, error))
}

fn str_arg<'a>(args: &'a JsonObject, key: &str) -> Result<&'a str, Reply> {
    match args.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s),
        _ => Err(invalid(format!(
            "`{key}` is required and must be a non-empty string"
        ))),
    }
}

/// Sends `notifications/progress` for one call: never before `every` has
/// passed, with a strictly increasing value (seconds elapsed).
struct Progress {
    token: Option<ProgressToken>,
    every: Duration,
    last_sent: Stamp,
    last_value: f64,
}

impl Progress {
    fn new(token: Option<ProgressToken>, every: Duration) -> Self {
        Self {
            token,
            every,
            last_sent: Stamp::now(),
            last_value: 0.0,
        }
    }

    async fn maybe_send(&mut self, peer: &Peer<RoleServer>, elapsed: Duration, message: String) {
        let Some(token) = &self.token else { return };
        let now = Stamp::now();
        if self.every.is_zero() || now.since(self.last_sent) < self.every {
            return;
        }
        let mut value = secs(elapsed);
        if value <= self.last_value {
            value = self.last_value + 0.1;
        }
        self.last_value = value;
        self.last_sent = now;
        let mut param = ProgressNotificationParam::new(token.clone(), value);
        param.message = Some(message);
        if let Err(error) = peer.notify_progress(param).await {
            tracing::warn!(%error, "progress not sent");
        }
    }
}

fn schema(value: Value) -> JsonObject {
    match value {
        Value::Object(map) => map,
        _ => JsonObject::new(),
    }
}

fn start_schema() -> JsonObject {
    schema(json!({
        "type": "object",
        "properties": {
            "deity": {
                "type": "string",
                "description": "Roster slug of the deity to delegate to, one of your handoffs (for example artemis)."
            },
            "handoff": {
                "type": "string",
                "description": "The work handoff: section 1 of team/handoff-template.md, starting with the line `# Handoff`."
            },
            "deadline_s": {
                "type": "integer",
                "minimum": 1,
                "description": "Seconds before the deity is stopped and the call reports deadline_exceeded (default set by the server)."
            }
        },
        "required": ["deity", "handoff"]
    }))
}

fn job_schema(with_timeout: bool) -> JsonObject {
    let mut properties = json!({
        "job": { "type": "string", "description": "Job id returned by delegate_start." }
    });
    let mut required = vec!["job"];
    if with_timeout {
        properties["timeout"] = json!({
            "type": "number",
            "minimum": 1,
            "maximum": MAX_WAIT_S,
            "description": "Seconds to wait, 1 to 600. Keep it below your own tool-call timeout (Codex: 50)."
        });
        required.push("timeout");
    }
    schema(json!({ "type": "object", "properties": properties, "required": required }))
}

/// The four tools.
pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "delegate",
            "Delegate work to a deity in another harness and wait for its verdict. The deity runs in its own \
             Herdr terminal; the result is read from its result file: status `done` with verdict PASS or FAIL, \
             or an error (refused, launch_failed, deadline_exceeded, cancelled, no_verdict, blocked, failed). \
             Use it when your client keeps long tool calls alive; otherwise use delegate_start and delegate_wait.",
            start_schema(),
        ),
        Tool::new(
            "delegate_start",
            "Start a delegation and return its job id at once. Then call delegate_wait with that job until the \
             status is not `running`.",
            start_schema(),
        ),
        Tool::new(
            "delegate_wait",
            "Wait at most `timeout` seconds for a job started by delegate_start. Returns status `running` (call \
             again) or the final outcome with its verdict. Works after a bridge restart.",
            job_schema(true),
        ),
        Tool::new(
            "delegate_cancel",
            "Stop a job started by delegate_start and return its outcome.",
            job_schema(false),
        ),
    ]
}

impl<T: Transport> Bridge<T> {
    pub fn new(settings: ServeSettings, manager: Arc<Manager<T>>) -> Self {
        Self { settings, manager }
    }

    fn caller(&self) -> Result<&str, Reply> {
        self.settings.caller.slug.as_deref().ok_or_else(|| {
            Reply::Refused(Refusal::new(
                RefusalCode::CallerUnset,
                format!(
                    "{} is not set in the server's environment",
                    guard::ENV_CALLER
                ),
            ))
        })
    }

    /// Every check of `delegate` and `delegate_start`, before any process.
    fn prepare<'a>(&self, args: &'a JsonObject) -> Result<Prepared<'a>, Reply> {
        let deity = str_arg(args, "deity")?;
        let handoff = str_arg(args, "handoff")?;
        let Some(root) = &self.settings.root else {
            return Err(Reply::Refused(Refusal::new(
                RefusalCode::RootUnresolved,
                format!(
                    "no Agentheon checkout: start the bridge with --root or set {} in its environment",
                    guard::ENV_ROOT
                ),
            )));
        };
        let table = LaunchTable::load(root).map_err(|e| Reply::Failed(e.to_string()))?;
        let roster = Roster::load(root).map_err(|e| Reply::Failed(e.to_string()))?;
        let template = HandoffTemplate::load(root).map_err(|e| Reply::Failed(e.to_string()))?;
        let plan = guard::plan(&roster, &table, &self.settings.caller, deity, root)
            .map_err(Reply::Refused)?;
        guard::check_handoff(handoff, &template.handoff_heading).map_err(Reply::Refused)?;
        let max = self.settings.max_deadline.as_secs();
        let deadline = match args.get("deadline_s") {
            None | Some(Value::Null) => self.settings.default_deadline,
            Some(value) => match value.as_u64() {
                Some(s) if (1..=max).contains(&s) => Duration::from_secs(s),
                _ => {
                    return Err(invalid(format!(
                        "`deadline_s` must be an integer from 1 to {max}"
                    )));
                }
            },
        };
        Ok(Prepared {
            plan,
            handoff,
            template,
            deadline,
        })
    }

    fn start(&self, args: &JsonObject, sync: bool) -> Result<Arc<JobHandle>, Reply> {
        let prepared = self.prepare(args)?;
        self.manager
            .start(
                &prepared.plan,
                prepared.handoff,
                &prepared.template.verdict_block,
                prepared.deadline,
                sync,
            )
            .map_err(Reply::from)
    }

    /// Wait for a job's outcome after a cancel, for its cleanup.
    async fn settle(&self, handle: &JobHandle) -> Reply {
        let started = Stamp::now();
        loop {
            if let Some(outcome) = handle.outcome() {
                return Reply::Outcome(Box::new(outcome));
            }
            let left = SETTLE.saturating_sub(Stamp::now().since(started));
            if left.is_zero() {
                return Reply::Failed(format!(
                    "cancel requested for job {}, which is still stopping; call delegate_wait for its outcome",
                    handle.id
                ));
            }
            clock::tick(left).await;
        }
    }

    async fn delegate(&self, args: &JsonObject, context: &RequestContext<RoleServer>) -> Reply {
        let handle = match self.start(args, true) {
            Ok(handle) => handle,
            Err(reply) => return reply,
        };
        let mut progress = Progress::new(
            context.meta.get_progress_token(),
            self.settings.progress_every,
        );
        loop {
            if let Some(outcome) = handle.outcome() {
                return Reply::Outcome(Box::new(outcome));
            }
            let message = format!("{} on {}: running", handle.deity, handle.harness);
            progress
                .maybe_send(&context.peer, handle.elapsed(), message)
                .await;
            tokio::select! {
                () = context.ct.cancelled() => {
                    tracing::info!(job = %handle.id, "caller cancelled the call: stopping the deity");
                    handle.cancel();
                    return self.settle(&handle).await;
                }
                () = clock::tick(clock::TICK) => {}
            }
        }
    }

    fn delegate_start(&self, args: &JsonObject) -> Reply {
        match self.start(args, false) {
            Ok(handle) => Reply::Running(json!({
                "job": handle.id,
                "status": "running",
                "deity": handle.deity,
                "harness": handle.harness,
                "terminal": handle.terminal,
                "deadline_s": handle.deadline_s,
                "next": "call delegate_wait with this job and a timeout below your tool-call timeout until status is not running",
            })),
            Err(reply) => reply,
        }
    }

    fn attach(&self, args: &JsonObject) -> Result<Attached, Reply> {
        let job = str_arg(args, "job")?;
        let caller = self.caller()?;
        self.manager.attach(job, caller).map_err(Reply::Refused)
    }

    async fn delegate_wait(
        &self,
        args: &JsonObject,
        context: &RequestContext<RoleServer>,
    ) -> Reply {
        let timeout = match args.get("timeout") {
            None | Some(Value::Null) => DEFAULT_WAIT_S,
            Some(value) => match value.as_f64() {
                Some(t) if t.is_finite() && t > 0.0 => t.clamp(1.0, MAX_WAIT_S),
                _ => return invalid("`timeout` must be a number of seconds from 1 to 600"),
            },
        };
        let handle = match self.attach(args) {
            Ok(Attached::Live(handle)) => handle,
            Ok(Attached::Finished(outcome)) => return Reply::Outcome(outcome),
            Err(reply) => return reply,
        };
        let until = Stamp::now().after(Duration::from_secs_f64(timeout));
        let mut progress = Progress::new(
            context.meta.get_progress_token(),
            self.settings.progress_every,
        );
        loop {
            if let Some(outcome) = handle.outcome() {
                return Reply::Outcome(Box::new(outcome));
            }
            let now = Stamp::now();
            if now >= until {
                return running(&handle);
            }
            let message = format!("{} on {}: waiting", handle.deity, handle.harness);
            progress
                .maybe_send(&context.peer, handle.elapsed(), message)
                .await;
            tokio::select! {
                // Cancelling a wait never cancels the job.
                () = context.ct.cancelled() => return running(&handle),
                () = clock::tick(until.since(now)) => {}
            }
        }
    }

    async fn delegate_cancel(&self, args: &JsonObject) -> Reply {
        match self.attach(args) {
            Ok(Attached::Live(handle)) => {
                handle.cancel();
                self.settle(&handle).await
            }
            Ok(Attached::Finished(outcome)) => Reply::Outcome(outcome),
            Err(reply) => reply,
        }
    }
}

impl<T: Transport> ServerHandler for Bridge<T> {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("agentheon", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Cross-harness delegation for the Agentheon pantheon (ADR-0007). Delegate only to deities in your \
                 handoffs, with a section 1 handoff. Use `delegate` if your client keeps long tool calls alive; \
                 otherwise `delegate_start`, then `delegate_wait` with a timeout below your tool-call timeout until \
                 the status is not `running`. Status `done` carries the verdict, PASS or FAIL; every other status is \
                 an error, never a success.",
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = request.arguments.unwrap_or_default();
        tracing::info!(tool = %request.name, "tools/call");
        let reply = match request.name.as_ref() {
            "delegate" => self.delegate(&args, &context).await,
            "delegate_start" => self.delegate_start(&args),
            "delegate_wait" => self.delegate_wait(&args, &context).await,
            "delegate_cancel" => self.delegate_cancel(&args).await,
            other => {
                return Err(ErrorData::invalid_params(
                    format!("unknown tool {other}"),
                    None,
                ));
            }
        };
        Ok(reply.into_result().into())
    }
}
