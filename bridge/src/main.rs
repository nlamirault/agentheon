// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! `agentheon-bridge serve`: the `agentheon` MCP server on stdio.
//! `agentheon-bridge watchdog`: the outer watchdog of one job, started by the
//! server itself.
//!
//! stdout carries the MCP stream only: logs go to stderr.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use agentheon_bridge::clock::{self, Stamp};
use agentheon_bridge::config::LaunchTable;
use agentheon_bridge::error::Error;
use agentheon_bridge::guard::CallerEnv;
use agentheon_bridge::job::{HerdrScope, is_terminal_prefix};
use agentheon_bridge::roster::Roster;
use agentheon_bridge::runner::{Manager, ManagerSettings, MonitorOptions, WatchdogSpawn};
use agentheon_bridge::server::{Bridge, ServeSettings};
use agentheon_bridge::template::HandoffTemplate;
use agentheon_bridge::transport::Hc;
use agentheon_bridge::watchdog::{self, Watch};
use clap::{Args, Parser, Subcommand};
use rmcp::ServiceExt;

#[derive(Parser)]
#[command(
    name = "agentheon-bridge",
    version,
    about = "delegate() MCP server: cross-harness delegation for the Agentheon pantheon (ADR-0007)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the `agentheon` MCP server on stdio.
    Serve(ServeArgs),
    /// Watch one job until its deadline (started by `serve`, not by hand).
    #[command(hide = true)]
    Watchdog(WatchdogArgs),
}

#[derive(Args)]
struct ServeArgs {
    /// Agentheon checkout: agents/*/README.md and agentheon.toml are read from it.
    #[arg(long)]
    root: PathBuf,
    /// Working directory of the delegated deities [default: the current directory].
    #[arg(long)]
    workdir: Option<PathBuf>,
    /// Directory of the job files [default: <workdir>/.agentheon/jobs].
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// Deadline of a delegation that names none, in seconds.
    #[arg(long, default_value_t = 900)]
    deadline: u64,
    /// Longest deadline a call may ask for, in seconds.
    #[arg(long, default_value_t = 3600)]
    max_deadline: u64,
    /// Seconds past the deadline before the watchdog stops the deity.
    #[arg(long, default_value_t = 15)]
    grace: u64,
    /// Seconds between two progress notifications; 0 sends none.
    #[arg(long, default_value_t = 30)]
    progress_every: u64,
    /// Seconds between two lookups of a deity's terminal.
    #[arg(long, default_value_t = 5)]
    status_every: u64,
    /// The Herdr Core command.
    #[arg(long, default_value = "hc")]
    hc: OsString,
    /// Prefix of the deity terminals' names (1 to 12 of a-z 0-9 - _).
    #[arg(long, default_value = "agentheon")]
    terminal_prefix: String,
    /// Use hc's default Herdr Core scope when neither HC_SESSION nor HC_SOCKET is set.
    #[arg(long)]
    allow_default_herdr_scope: bool,
    /// Log level on stderr: error, warn, info, debug or trace.
    #[arg(long, default_value = "info")]
    log_level: tracing::Level,
}

#[derive(Args)]
struct WatchdogArgs {
    #[arg(long)]
    job_dir: PathBuf,
    #[arg(long)]
    terminal: String,
    #[arg(long)]
    deadline_ns: u64,
    #[arg(long)]
    grace: u64,
    #[arg(long)]
    hc: OsString,
}

fn absolute(path: &Path) -> Result<PathBuf, Error> {
    std::path::absolute(path).map_err(|source| Error::io("resolve", path, source))
}

fn serve(args: ServeArgs) -> Result<(), Error> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(args.log_level)
        .init();
    if args.deadline == 0 || args.deadline > args.max_deadline {
        return Err(Error::Setting(format!(
            "--deadline must be from 1 to --max-deadline ({})",
            args.max_deadline
        )));
    }
    if !is_terminal_prefix(&args.terminal_prefix) {
        return Err(Error::Setting(
            "--terminal-prefix must be 1 to 12 of a-z 0-9 - _".into(),
        ));
    }
    let root = absolute(&args.root)?;
    let workdir = match &args.workdir {
        Some(dir) => absolute(dir)?,
        None => std::env::current_dir().map_err(|source| Error::io("read", ".", source))?,
    };
    let state_dir = match &args.state_dir {
        Some(dir) => absolute(dir)?,
        None => workdir.join(".agentheon").join("jobs"),
    };

    // Fail fast on a checkout the bridge cannot read; every call reads it
    // again, so edits apply without a restart.
    LaunchTable::load(&root)?;
    HandoffTemplate::load(&root)?;
    let roster = Roster::load(&root)?;
    let caller = CallerEnv::from_env();
    let scope = HerdrScope::from_env(args.allow_default_herdr_scope);
    tracing::info!(
        root = %root.display(),
        workdir = %workdir.display(),
        state_dir = %state_dir.display(),
        deities = roster.len(),
        caller = ?caller.slug,
        caller_harness = ?caller.harness,
        herdr_scope = ?scope.as_ref().map(|s| s.source),
        deadline_clock = clock::DEADLINE_CLOCK_NAME,
        "agentheon bridge starting"
    );
    if caller.slug.is_none() {
        tracing::warn!("AGENTHEON_CALLER is not set: every delegation will be refused");
    }
    if caller.harness.is_none() {
        tracing::warn!("AGENTHEON_HARNESS is not set: every delegation will be refused");
    }
    if scope.is_none() {
        tracing::warn!("neither HC_SESSION nor HC_SOCKET is set: every delegation will be refused");
    }

    let exe = std::env::current_exe()
        .map_err(|source| Error::io("locate", "the bridge binary", source))?;
    let manager = Arc::new(Manager::new(
        Hc::new(args.hc.clone()),
        ManagerSettings {
            workdir,
            state_dir,
            terminal_prefix: args.terminal_prefix,
            grace: Duration::from_secs(args.grace),
            scope,
            monitor: MonitorOptions {
                status_every: Duration::from_secs(args.status_every),
                watchdog: Some(WatchdogSpawn { exe, hc: args.hc }),
            },
        },
    ));
    let bridge = Bridge::new(
        ServeSettings {
            root,
            default_deadline: Duration::from_secs(args.deadline),
            max_deadline: Duration::from_secs(args.max_deadline),
            progress_every: Duration::from_secs(args.progress_every),
            caller,
        },
        Arc::clone(&manager),
    );

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|source| Error::io("start", "the tokio runtime", source))?;
    runtime.block_on(async move {
        clock::start_heartbeat();
        let service = bridge
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|error| Error::Mcp(error.to_string()))?;
        let quit = service.waiting().await;
        tracing::info!(?quit, "MCP session ended");
        manager.shutdown(Duration::from_secs(60)).await;
        Ok(())
    })
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Serve(args) => serve(args),
        Command::Watchdog(args) => watchdog::run(&Watch {
            job_dir: args.job_dir,
            terminal: args.terminal,
            deadline: Stamp::from_nanos(args.deadline_ns),
            grace: Duration::from_secs(args.grace),
            hc: args.hc,
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "agentheon-bridge stopped");
            eprintln!("agentheon-bridge: {error}");
            ExitCode::FAILURE
        }
    }
}
