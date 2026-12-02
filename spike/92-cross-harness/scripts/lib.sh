#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

# lib.sh — shared paths and helpers for the issue #92 spike scripts.
#
# Sourced, not executed. Every path is derived from this file's location, so
# the scripts run from any working directory and never hard-code a local path.
#
#   SPIKE   spike/92-cross-harness (absolute, resolved at run time)
#   ROOT    repository root; every test agent starts here
#   RAW     raw captures (stream-json, screens); gitignored, may hold local paths
#   EVID    sanitized evidence, safe to publish

# The variables below are used by the scripts that source this file.
# shellcheck disable=SC2034
SPIKE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(cd "${SPIKE}/../.." && pwd)"
RAW="${SPIKE}/evidence/raw"
EVID="${SPIKE}/evidence"
PLUGIN="${SPIKE}/plugin"
PLUGIN_NAME="agentheon-spike92"
mkdir -p "${RAW}" "${SPIKE}/results"

# Cheapest model each harness offers (verified per harness in FINDINGS.md).
CLAUDE_MODEL="haiku"
CODEX_MODEL="gpt-6-luna"

# sanitize — stdin filter: rewrite local identifiers so a capture can be published.
# Repository paths become relative (or <repo>), the main checkout of this
# worktree becomes <main-checkout>, in absolute and in ~ form, before the home
# directory and the account name are masked.
sanitize() {
  local user main root_t main_t
  user="$(id -un)"
  main="$(dirname "$(git -C "${ROOT}" rev-parse --path-format=absolute --git-common-dir)")"
  root_t="~${ROOT#"${HOME}"}"
  main_t="~${main#"${HOME}"}"
  sed -e "s|${ROOT}/||g" -e "s|${ROOT}|<repo>|g" -e "s|${root_t}/||g" -e "s|${root_t}|<repo>|g" \
    -e "s|${main}|<main-checkout>|g" -e "s|${main_t}|<main-checkout>|g" \
    -e "s|${HOME}|~|g" -e "s|/Users/${user}|~|g" -e "s|${user}|<user>|g" -e 's/[[:space:]]*$//'
}

# hc_quote ARG... — one shell-quoted command line, for `hc run "<line>"`.
hc_quote() {
  printf '%q ' "$@"
}
