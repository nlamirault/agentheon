// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The outer watchdog of one job (ADR-0007, Deadline): a process of its own,
//! in its own process group, started by the bridge for every launched deity.
//! It keeps running when the bridge is stopped, hung or dead. At the deadline
//! plus a grace period, unless the bridge wrote the job's `done` marker, it:
//!
//! 1. saves the deity's screen, for diagnosis only;
//! 2. ends and removes the deity's terminal (`hc kill`, `hc rm`), addressed
//!    by what `hc run --json` returned, never by a name another job could
//!    reuse;
//! 3. writes a marker the bridge reads, so the job reports
//!    `deadline_exceeded` even when the bridge itself was stalled.
//!
//! It never sleeps longer than one tick and reads the deadline clock every
//! tick, so a host sleep counts. Every `hc` call has a timeout.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Serialize;

use crate::clock::{self, Stamp, TICK, secs};
use crate::error::Error;
use crate::job::{JobDir, write_atomic};

/// Timeout of each `hc` call the watchdog makes.
const HC_TIMEOUT: Duration = Duration::from_secs(20);

/// Exit status recorded for an `hc` call that timed out.
const TIMED_OUT: i32 = 124;
/// Exit status recorded for an `hc` call that could not start.
const NOT_STARTED: i32 = 127;
/// Exit status recorded for an `hc` call ended by a signal.
const SIGNALLED: i32 = -1;

/// What the watchdog watches.
#[derive(Clone, Debug)]
pub struct Watch {
    pub job_dir: PathBuf,
    /// The terminal address `hc run --json` returned.
    pub terminal: String,
    /// The job's deadline on the deadline clock.
    pub deadline: Stamp,
    pub grace: Duration,
    pub hc: OsString,
}

#[derive(Serialize)]
struct HcCodes {
    read: i32,
    kill: i32,
    rm: i32,
}

#[derive(Serialize)]
struct Marker<'a> {
    event: &'static str,
    terminal: &'a str,
    overrun_s: f64,
    hc_rc: HcCodes,
    clock: &'static str,
    unix_ms: u64,
}

/// Run `hc` with a timeout on the deadline clock; return its exit code.
fn hc(program: &OsString, args: &[&str], stdout: Stdio) -> i32 {
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return NOT_STARTED;
    };
    let started = Stamp::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().unwrap_or(SIGNALLED),
            Ok(None) if Stamp::now().since(started) >= HC_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return TIMED_OUT;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return NOT_STARTED,
        }
    }
}

/// Watch one job until its `done` marker or the deadline plus grace.
pub fn run(watch: &Watch) -> Result<(), Error> {
    let dir = JobDir::new(&watch.job_dir);
    let fire_at = watch.deadline.after(watch.grace);
    loop {
        if dir.done().exists() || !dir.path().is_dir() {
            return Ok(());
        }
        let now = Stamp::now();
        if now >= fire_at {
            break;
        }
        std::thread::sleep(fire_at.since(now).min(TICK));
    }

    let screen = std::fs::File::create(dir.path().join("screen-watchdog.txt"))
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let read = hc(
        &watch.hc,
        &["read", &watch.terminal, "--lines", "200"],
        screen,
    );
    let kill = hc(&watch.hc, &["kill", &watch.terminal], Stdio::null());
    let rm = hc(&watch.hc, &["rm", &watch.terminal], Stdio::null());
    let marker = Marker {
        event: "watchdog_fired",
        terminal: &watch.terminal,
        overrun_s: secs(Stamp::now().since(watch.deadline)),
        hc_rc: HcCodes { read, kill, rm },
        clock: clock::DEADLINE_CLOCK_NAME,
        unix_ms: clock::unix_ms(),
    };
    let body = serde_json::to_vec_pretty(&marker).map_err(|source| Error::JobFile {
        path: dir.watchdog_marker(),
        source,
    })?;
    write_atomic(&dir.watchdog_marker(), &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_down_on_the_done_marker() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("done"), "").unwrap();
        let watch = Watch {
            job_dir: dir.path().to_path_buf(),
            terminal: "t1".into(),
            deadline: Stamp::now(),
            grace: Duration::ZERO,
            hc: "false".into(),
        };
        run(&watch).unwrap();
        assert!(!dir.path().join("watchdog.json").exists());
    }

    #[test]
    fn fires_at_the_deadline_plus_grace() {
        let dir = tempfile::tempdir().unwrap();
        let watch = Watch {
            job_dir: dir.path().to_path_buf(),
            terminal: "t1".into(),
            deadline: Stamp::now().before(Duration::from_secs(5)),
            grace: Duration::from_secs(1),
            hc: "true".into(),
        };
        run(&watch).unwrap();
        let marker: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("watchdog.json")).unwrap())
                .unwrap();
        assert_eq!(marker["event"], "watchdog_fired");
        assert_eq!(marker["hc_rc"]["kill"], 0);
        assert!(marker["overrun_s"].as_f64().unwrap() >= 5.0);
    }
}
