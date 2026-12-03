// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! `agentheon-bridge`: the `delegate()` MCP server of ADR-0007
//! (docs/decisions/0007-harness-agnostic-pantheon.md).
//!
//! A caller (Zeus, an executive) delegates to a deity that runs in another
//! harness. The bridge checks the guardrails, starts the deity in a Herdr
//! Core terminal of its own, gives it a handoff file, and returns the one
//! verdict line of its result file, or an explicit error. The deadline is
//! measured on a clock that counts host sleep, checked before the verdict,
//! and enforced by an outer watchdog process.

pub mod clock;
pub mod config;
pub mod error;
pub mod guard;
pub mod job;
pub mod roster;
pub mod runner;
pub mod server;
pub mod template;
pub mod transport;
pub mod verdict;
pub mod watchdog;
