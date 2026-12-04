#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

# lib.sh — shared paths and helpers for the issue #102 spike scripts.
#
# Sourced, not executed. Every path is derived from this file's location, so
# the scripts run from any working directory and never hard-code a local path.
#
#   SPIKE   spike/102-interactive-long (absolute, resolved at run time)
#   ROOT    repository root; every test agent starts here
#   RAW     raw captures (screens, transcripts, logs); gitignored
#   EVID    sanitized evidence, safe to publish

# The variables below are used by the scripts that source this file.
# shellcheck disable=SC2034
SPIKE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(cd "${SPIKE}/../.." && pwd)"
RAW="${SPIKE}/evidence/raw"
EVID="${SPIKE}/evidence"
PLUGIN="${SPIKE}/plugin"
PLUGIN_NAME="agentheon-spike102"
PLUGIN_MCP="${SPIKE}/plugin-mcp"
PLUGIN_MCP_NAME="agentheon-spike102-mcp"
BRIDGE_LOG="${RAW}/bridge.log"
mkdir -p "${RAW}" "${SPIKE}/results"

# Cheapest model each harness offers (spike #92, FINDINGS.md "Environment").
CLAUDE_MODEL="haiku"
CODEX_MODEL="gpt-6-luna"

# sanitize — stdin filter: rewrite local identifiers so a capture can be
# published. Repository paths become relative (or <repo>), the main checkout
# becomes <main-checkout>, then the home directory, the account name, the git
# identity, the GitHub login and the host name are masked. Nothing here is
# written to a file: every value is computed at run time.
sanitize() {
  local user main root_t main_t name email login host pair
  local -a expr=()
  user="$(id -un)"
  main="$(git -C "${ROOT}" rev-parse --path-format=absolute --git-common-dir 2> /dev/null || true)"
  main="${main:+$(dirname "${main}")}"
  root_t="~${ROOT#"${HOME}"}"
  main_t="${main:+~${main#"${HOME}"}}"
  name="$(git -C "${ROOT}" config user.name 2> /dev/null || true)"
  email="$(git -C "${ROOT}" config user.email 2> /dev/null || true)"
  login="${SPIKE102_GH_LOGIN:-}"
  host="$(hostname -s)"
  # Ordered from the most to the least specific; an empty value is skipped.
  for pair in "${ROOT}/|" "${ROOT}|<repo>" "${root_t}/|" "${root_t}|<repo>" \
    "${main}|<main-checkout>" "${main_t}|<main-checkout>" "${HOME}|~" "/Users/${user}|~" \
    "${email}|<email>" "${name}|<name>" "${login}|<login>" "${host}|<host>" "${user}|<user>"; do
    [[ -n "${pair%%|*}" ]] && expr+=(-e "s|${pair%%|*}|${pair#*|}|g")
  done
  sed "${expr[@]}" -e "s|/private/tmp/[^ \"']*|<tmp>|g" -e 's/[[:space:]]*$//' |
    sed -E -e 's/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/<email>/g' \
      -e 's/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/<uuid>/g' \
      -e 's/(Request ID: )[^)]*/\1<id>/g' -e 's/("providerCallId": ")[^"]*/\1<id>/g'
}

# hc_quote ARG... — one shell-quoted command line, for `hc run "<line>"`.
hc_quote() {
  printf '%q ' "$@"
}

# live_spike2 — names of the spike2-* terminals still listed by hc.
live_spike2() {
  hc ls --all --json | python3 -I -c 'import json,sys; print([t.get("name") for t in json.load(sys.stdin)["terminals"] if (t.get("name") or "").startswith("spike2")])'
}

# bridge_lines_since N — bridge.log lines after line N (N from `bridge_mark`).
bridge_mark() {
  if [[ -e "${BRIDGE_LOG}" ]]; then wc -l < "${BRIDGE_LOG}" | tr -d ' '; else echo 0; fi
}
bridge_lines_since() {
  [[ -e "${BRIDGE_LOG}" ]] && tail -n "+$(($1 + 1))" "${BRIDGE_LOG}" || true
}

# reap_deities — kill and remove leftover deity terminals of this spike
# (named spike2-<harness>-artemis-<job>), by address. Safety net only: the
# bridge already removes its own terminal.
reap_deities() {
  local addr
  for addr in $(hc ls --all --json | python3 -I -c 'import json,sys; print(" ".join(t["address"] for t in json.load(sys.stdin)["terminals"] if (t.get("name") or "").startswith("spike2-") and "-artemis" in (t.get("name") or "")))'); do
    hc kill "${addr}" > /dev/null 2>&1 || true
    hc rm "${addr}" > /dev/null 2>&1 || true
  done
}

# reap_watchdogs — end leftover spike #102 watchdog processes (ours only).
reap_watchdogs() {
  pkill -f "102-interactive-long/bridge/watchdog.py --terminal spike2-" 2>/dev/null || true
}

# keep_awake — hold an idle-sleep assertion for the life of the calling
# script (process-scoped `caffeinate -i -w <pid>`, no setting changed). Spike
# #92 lost 448 s to an idle sleep in the middle of a delegation.
keep_awake() {
  caffeinate -i -w "$$" &
}
