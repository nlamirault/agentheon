// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The transport that runs a deity: Herdr Core (`hc`) today, behind a small
//! trait so another backend such as ACP can be added (ADR-0007, Transport).
//!
//! Every `hc` call is a subprocess with a timeout measured on the deadline
//! clock, its stdin closed and its output captured: the bridge's own stdout is
//! the MCP stream.

use std::ffi::OsString;
use std::future::Future;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;

use crate::clock::{self, Stamp};
use crate::job::HerdrScope;

/// Timeout of one `hc` call.
pub const HC_CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// How a transport call failed.
#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("cannot run {program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{command} timed out after {seconds} s")]
    Timeout { command: String, seconds: u64 },
    #[error("{command} failed: {detail}")]
    Failed { command: String, detail: String },
}

/// What to start.
#[derive(Debug, Clone, Copy)]
pub struct LaunchSpec<'a> {
    /// Terminal name, unique per job.
    pub name: &'a str,
    pub cwd: &'a Path,
    /// Full argv, prompt included.
    pub argv: &'a [String],
    pub scope: &'a HerdrScope,
}

/// The program's own report of what it is doing (`hc` OSC 7501 status).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct AgentStatus {
    /// idle, working, done, blocked or error.
    #[serde(default)]
    pub state: String,
    /// permission, question or auth, when blocked.
    #[serde(default)]
    pub kind: Option<String>,
}

/// The part of `hc get --json` the bridge reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct TerminalView {
    #[serde(default)]
    pub address: Option<String>,
    /// "live" or "finished".
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub status: Option<AgentStatus>,
    #[serde(default)]
    pub exit_code: Option<i64>,
}

impl TerminalView {
    pub fn is_finished(&self) -> bool {
        self.state == "finished"
    }
    pub fn is_blocked(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.state == "blocked")
    }
}

/// A backend that runs one deity per job in a terminal of its own.
pub trait Transport: Send + Sync + 'static {
    /// Start the deity and return the terminal's address.
    fn launch(
        &self,
        spec: LaunchSpec<'_>,
    ) -> impl Future<Output = Result<String, TransportError>> + Send;
    /// Look a terminal up by address or name.
    fn get(
        &self,
        scope: &HerdrScope,
        terminal: &str,
    ) -> impl Future<Output = Result<TerminalView, TransportError>> + Send;
    /// Save the terminal's screen to a file, for diagnosis only.
    fn save_screen(
        &self,
        scope: &HerdrScope,
        address: &str,
        path: &Path,
    ) -> impl Future<Output = ()> + Send;
    /// End the deity's program and remove its terminal.
    fn stop(&self, scope: &HerdrScope, address: &str) -> impl Future<Output = ()> + Send;
}

/// Herdr Core, through the `hc` command line.
#[derive(Debug, Clone)]
pub struct Hc {
    program: OsString,
}

#[derive(Deserialize)]
struct RunResult {
    address: String,
}

fn excerpt(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim();
    let mut out: String = text.chars().take(300).collect();
    if text.chars().count() > 300 {
        out.push('…');
    }
    out
}

impl Hc {
    pub fn new(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
        }
    }

    fn command(&self, scope: &HerdrScope, args: &[&str]) -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new(&self.program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for key in HerdrScope::inherited_to_remove() {
            cmd.env_remove(key);
        }
        cmd.envs(&scope.env);
        cmd
    }

    /// Run `hc <args>` and return its stdout; fail on a non-zero exit.
    async fn call(&self, scope: &HerdrScope, args: &[&str]) -> Result<Vec<u8>, TransportError> {
        let label = format!("hc {}", args.first().copied().unwrap_or_default());
        let output = run_bounded(self.command(scope, args), &label, HC_CALL_TIMEOUT).await?;
        if output.status.success() {
            tracing::debug!(command = %label, "ok");
            Ok(output.stdout)
        } else {
            let detail = if output.stderr.is_empty() {
                excerpt(&output.stdout)
            } else {
                excerpt(&output.stderr)
            };
            Err(TransportError::Failed {
                command: label,
                detail: format!("{} ({detail})", output.status),
            })
        }
    }
}

/// Run a command with a timeout measured on the deadline clock, in ticks, so
/// a host sleep counts. The child is killed when the timeout passes.
pub async fn run_bounded(
    mut cmd: tokio::process::Command,
    label: &str,
    timeout: Duration,
) -> Result<std::process::Output, TransportError> {
    let child = cmd.spawn().map_err(|source| TransportError::Spawn {
        program: label.to_owned(),
        source,
    })?;
    let started = Stamp::now();
    let output = child.wait_with_output();
    tokio::pin!(output);
    loop {
        let left = timeout.saturating_sub(Stamp::now().since(started));
        if left.is_zero() {
            // Dropping the future drops the child: kill_on_drop ends it.
            return Err(TransportError::Timeout {
                command: label.to_owned(),
                seconds: timeout.as_secs(),
            });
        }
        tokio::select! {
            result = &mut output => {
                return result.map_err(|source| TransportError::Spawn { program: label.to_owned(), source });
            }
            () = clock::tick(left) => {}
        }
    }
}

impl Transport for Hc {
    async fn launch(&self, spec: LaunchSpec<'_>) -> Result<String, TransportError> {
        let cwd = spec.cwd.to_string_lossy();
        let mut args: Vec<&str> = vec![
            "run",
            "--bg",
            "--json",
            "--name",
            spec.name,
            "--cwd",
            &cwd,
            // No notes typed into the caller's terminal (the parent).
            "--no-notify",
            "--",
        ];
        args.extend(spec.argv.iter().map(String::as_str));
        let stdout = self.call(spec.scope, &args).await?;
        let run: RunResult =
            serde_json::from_slice(&stdout).map_err(|error| TransportError::Failed {
                command: "hc run".into(),
                detail: format!("no address in its JSON output: {error}"),
            })?;
        Ok(run.address)
    }

    async fn get(
        &self,
        scope: &HerdrScope,
        terminal: &str,
    ) -> Result<TerminalView, TransportError> {
        let stdout = self.call(scope, &["get", terminal, "--json"]).await?;
        serde_json::from_slice(&stdout).map_err(|error| TransportError::Failed {
            command: "hc get".into(),
            detail: format!("unreadable JSON: {error}"),
        })
    }

    async fn save_screen(&self, scope: &HerdrScope, address: &str, path: &Path) {
        match self.call(scope, &["read", address, "--lines", "200"]).await {
            Ok(screen) => {
                if let Err(error) = std::fs::write(path, screen) {
                    tracing::warn!(%error, path = %path.display(), "screen not saved");
                }
            }
            Err(error) => tracing::warn!(%error, %address, "screen not read"),
        }
    }

    async fn stop(&self, scope: &HerdrScope, address: &str) {
        if let Err(error) = self.call(scope, &["kill", address]).await {
            tracing::warn!(%error, %address, "hc kill");
        }
        // `hc rm` removes a finished terminal: give the kill a moment once.
        for attempt in 0..2 {
            match self.call(scope, &["rm", address]).await {
                Ok(_) => return,
                Err(error) if attempt == 0 => {
                    tracing::debug!(%error, %address, "hc rm, retrying");
                    clock::sleep(Duration::from_secs(1)).await;
                }
                Err(error) => tracing::warn!(%error, %address, "hc rm"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hc_get_json() {
        let view: TerminalView = serde_json::from_str(
            r#"{"address":"t7","state":"live","status":{"app":"claude-code","state":"blocked","kind":"permission","msg":"x"},"labels":{},"cols":80}"#,
        )
        .unwrap();
        assert!(view.is_blocked());
        assert!(!view.is_finished());
        let view: TerminalView = serde_json::from_str(
            r#"{"address":"t7","state":"finished","status":null,"exit_code":0}"#,
        )
        .unwrap();
        assert!(view.is_finished());
        assert_eq!(view.exit_code, Some(0));
    }

    #[tokio::test]
    async fn subprocess_timeouts_kill_the_child() {
        let mut cmd = tokio::process::Command::new("sleep");
        cmd.arg("30").kill_on_drop(true);
        let started = Stamp::now();
        let err = run_bounded(cmd, "sleep", Duration::from_secs(1))
            .await
            .unwrap_err();
        assert!(matches!(err, TransportError::Timeout { .. }), "{err}");
        assert!(Stamp::now().since(started) < Duration::from_secs(5));
    }
}
