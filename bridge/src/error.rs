// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Errors of the bridge itself. A refused delegation is not an error: it is a
//! [`crate::guard::Refusal`] returned to the caller as a tool result.

use std::path::PathBuf;

/// Everything that can go wrong inside the bridge.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file or directory could not be read, written or created.
    #[error("{action} {path}: {source}")]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// `agentheon.toml` is not valid TOML or does not match the schema.
    #[error("invalid {path}: {source}")]
    Config {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    /// A job file is not valid JSON or does not match the job schema.
    #[error("invalid job file {path}: {source}")]
    JobFile {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    /// `team/handoff-template.md` lacks a section the bridge needs.
    #[error("invalid {path}: {reason}")]
    Template { path: PathBuf, reason: String },
    /// The agentheon checkout has no deity.
    #[error("no deity found under {0}")]
    EmptyRoster(PathBuf),
    /// A subprocess could not be started.
    #[error("cannot start {program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    /// A command-line value is out of range.
    #[error("invalid setting: {0}")]
    Setting(String),
    /// The MCP transport failed.
    #[error("MCP server: {0}")]
    Mcp(String),
}

impl Error {
    /// Wrap an I/O error with what was being done and where.
    pub fn io(action: &'static str, path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            action,
            path: path.into(),
            source,
        }
    }
}
