// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The deadline clock (ADR-0007, section Deadline).
//!
//! Every deadline is measured on a clock that keeps counting while the host
//! sleeps. #92 lost 448 s to a host idle sleep, and on macOS
//! `std::time::Instant` (like Python's `time.monotonic()`) does not count
//! sleep. So the clock is read explicitly with `clock_gettime(2)`:
//!
//! - macOS and the other Unix systems: `CLOCK_MONOTONIC`, which on macOS
//!   "will continue to increment while the system is asleep" (`man
//!   clock_gettime`).
//! - Linux: `CLOCK_BOOTTIME`. Linux's `CLOCK_MONOTONIC` "does not count time
//!   that the system is suspended" (`man 2 clock_gettime`); `CLOCK_BOOTTIME`
//!   is the Linux clock that does, so the property the ADR asks for holds on
//!   the CI runner too.
//!
//! `Instant` is kept as the "awake" clock: comparing both tells a host sleep
//! (only the deadline clock jumped) from a stalled process (both jumped).
//!
//! Tokio timers run on `Instant`, so no wait in the bridge is longer than
//! [`TICK`]: every loop sleeps one tick and reads the deadline clock again.

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustix::time::{ClockId, clock_gettime};
use serde::{Deserialize, Serialize};

#[cfg(any(target_os = "linux", target_os = "android"))]
const DEADLINE_CLOCK: ClockId = ClockId::Boottime;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const DEADLINE_CLOCK: ClockId = ClockId::Monotonic;

/// Name of the clock the deadline is measured on, for reports.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub const DEADLINE_CLOCK_NAME: &str = "CLOCK_BOOTTIME";
/// Name of the clock the deadline is measured on, for reports.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub const DEADLINE_CLOCK_NAME: &str = "CLOCK_MONOTONIC";

/// The longest single sleep anywhere in the bridge and the watchdog.
pub const TICK: Duration = Duration::from_millis(500);

/// A gap in the heartbeat longer than this is recorded as a pause.
const PAUSE_GAP: Duration = Duration::from_secs(3);

/// A point on the deadline clock, in nanoseconds. The value is shared by every
/// process of the host until it reboots, so it can be stored in a job file and
/// read by the watchdog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Stamp(u64);

impl Stamp {
    /// Read the deadline clock now.
    pub fn now() -> Self {
        let ts = clock_gettime(DEADLINE_CLOCK);
        let secs = u64::try_from(ts.tv_sec).unwrap_or(0);
        let nanos = u64::try_from(ts.tv_nsec).unwrap_or(0);
        Self(secs.saturating_mul(1_000_000_000).saturating_add(nanos))
    }

    /// A stamp from its raw nanoseconds (job file, watchdog argument).
    pub const fn from_nanos(nanos: u64) -> Self {
        Self(nanos)
    }

    /// The raw nanoseconds.
    pub const fn as_nanos(self) -> u64 {
        self.0
    }

    /// This stamp moved forward by `by`.
    pub fn after(self, by: Duration) -> Self {
        Self(
            self.0
                .saturating_add(u64::try_from(by.as_nanos()).unwrap_or(u64::MAX)),
        )
    }

    /// This stamp moved back by `by` (saturating at zero).
    pub fn before(self, by: Duration) -> Self {
        Self(
            self.0
                .saturating_sub(u64::try_from(by.as_nanos()).unwrap_or(u64::MAX)),
        )
    }

    /// Time from `earlier` to this stamp, zero if `earlier` is later.
    pub fn since(self, earlier: Stamp) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0))
    }
}

/// Seconds rounded to one decimal, for reports.
pub fn secs(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 10.0).round() / 10.0
}

/// Milliseconds since the Unix epoch (wall clock, for reports only).
pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Sleep one tick at most: never longer than `left` or [`TICK`].
pub async fn tick(left: Duration) {
    tokio::time::sleep(left.min(TICK)).await;
}

/// Sleep `duration` on the deadline clock, one tick at a time.
pub async fn sleep(duration: Duration) {
    let start = Stamp::now();
    loop {
        let left = duration.saturating_sub(Stamp::now().since(start));
        if left.is_zero() {
            return;
        }
        tick(left).await;
    }
}

/// What a heartbeat gap was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseKind {
    /// Only the deadline clock jumped: the host slept.
    HostSleep,
    /// Both clocks jumped: this process was stopped or starved.
    ProcessStalled,
}

/// A gap seen by the heartbeat, longer than 3 s.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pause {
    /// Deadline clock at the start of the gap, in nanoseconds.
    pub at_ns: u64,
    /// Length of the gap on the deadline clock.
    pub gap_s: f64,
    /// Length of the gap on the awake clock (`Instant`).
    pub awake_gap_s: f64,
    /// What the two clocks say the gap was.
    pub kind: PauseKind,
}

fn pauses() -> MutexGuard<'static, Vec<Pause>> {
    static PAUSES: OnceLock<Mutex<Vec<Pause>>> = OnceLock::new();
    PAUSES
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Classify a gap from its length on both clocks.
pub fn classify(gap: Duration, awake_gap: Duration) -> PauseKind {
    if awake_gap < gap / 2 {
        PauseKind::HostSleep
    } else {
        PauseKind::ProcessStalled
    }
}

/// Start the heartbeat thread once: it ticks every second and records every
/// gap longer than 3 s with both clocks, so a report can say why it is late.
pub fn start_heartbeat() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("heartbeat".into())
        .spawn(|| {
            let mut last = Stamp::now();
            let mut last_awake = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let now = Stamp::now();
                let now_awake = Instant::now();
                let gap = now.since(last);
                if gap > PAUSE_GAP {
                    let awake_gap = now_awake.saturating_duration_since(last_awake);
                    let pause = Pause {
                        at_ns: last.as_nanos(),
                        gap_s: secs(gap),
                        awake_gap_s: secs(awake_gap),
                        kind: classify(gap, awake_gap),
                    };
                    tracing::warn!(?pause, "heartbeat gap");
                    pauses().push(pause);
                }
                last = now;
                last_awake = now_awake;
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "heartbeat thread not started; pauses will not be reported");
    }
}

/// Every pause recorded since `from`.
pub fn pauses_since(from: Stamp) -> Vec<Pause> {
    pauses()
        .iter()
        .filter(|p| p.at_ns >= from.as_nanos())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_arithmetic_saturates() {
        let s = Stamp::from_nanos(5_000_000_000);
        assert_eq!(s.after(Duration::from_secs(1)).as_nanos(), 6_000_000_000);
        assert_eq!(s.before(Duration::from_secs(10)).as_nanos(), 0);
        assert_eq!(s.since(s.after(Duration::from_secs(1))), Duration::ZERO);
        assert_eq!(
            s.after(Duration::from_secs(2)).since(s),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn deadline_clock_moves_forward() {
        let a = Stamp::now();
        std::thread::sleep(Duration::from_millis(5));
        assert!(Stamp::now() > a);
    }

    #[test]
    fn a_gap_on_the_deadline_clock_only_is_a_host_sleep() {
        assert_eq!(
            classify(Duration::from_secs(448), Duration::from_secs(1)),
            PauseKind::HostSleep
        );
        assert_eq!(
            classify(Duration::from_secs(120), Duration::from_secs(120)),
            PauseKind::ProcessStalled
        );
    }
}
