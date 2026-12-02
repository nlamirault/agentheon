#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# zeus-print.sh — headless Claude Zeus (`claude -p`) through the spike #102
# bridge, for the cases that do not need an interactive session.
#
#   zeus-print.sh x1e   # Zeus -> headless Codex (`codex exec`) Artemis (AC5)
#   zeus-print.sh p0    # 200 s task, CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=60000, no progress
#   zeus-print.sh p1    # same, bridge sends notifications/progress every 20 s
#
# Same flags as spike #92's cross-harness.sh, with this spike's plugin and
# bridge. Zeus runs in a Herdr Core terminal named spike2-zeus-<case>.

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: zeus-print.sh <x1e|p0|p1>}"
case "${case_id}" in
  x1e) handoff=x1e-codex-exec deadline=300 extra_env=(MCP_TOOL_TIMEOUT=900000) ;;
  p0) handoff=s1-short-sleep-opencode deadline=600 extra_env=(CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=60000 SPIKE102_PROGRESS_EVERY=0) ;;
  p1) handoff=s1-short-sleep-opencode deadline=600 extra_env=(CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=60000 SPIKE102_PROGRESS_EVERY=20) ;;
  *) echo "unknown case: ${case_id}" >&2; exit 2 ;;
esac

keep_awake
out="${RAW}/${case_id}"
mkdir -p "${out}"
mark="$(bridge_mark)"
cmd=(
  env CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1 "SPIKE102_TAG=${case_id}" "SPIKE102_DEADLINE=${deadline}" "${extra_env[@]}"
  claude -p
  --plugin-dir "${PLUGIN}"
  --agent "${PLUGIN_NAME}:zeus"
  --model "${CLAUDE_MODEL}"
  --setting-sources project
  --mcp-config "${SPIKE}/bridge/mcp.json"
  --strict-mcp-config
  --allowedTools "mcp__spike102__delegate mcp__spike102__delegate_wait"
  --permission-prompts none
  --no-session-persistence
  --max-budget-usd 1
  --output-format stream-json --verbose
  -- "Handoff file: spike/102-interactive-long/handoffs/${handoff}.md. Route it."
)
printf '%s\n' "${cmd[@]}" > "${out}/argv.txt"
start="$(date +%s)"
hc run --name "spike2-zeus-${case_id}" --cwd "${ROOT}" --no-notify --rm --timeout 1200 \
  "$(hc_quote "${cmd[@]}") > $(printf '%q' "${out}/stream.jsonl") 2>&1" || true
end="$(date +%s)"
bridge_lines_since "${mark}" | grep "\"tag\": \"${case_id}\"" > "${out}/bridge.log" || true
reap_deities
reap_watchdogs
{
  echo "case=${case_id} wall_seconds=$((end - start))"
  python3 -I "${SPIKE}/scripts/summarize-stream.py" "${out}/stream.jsonl"
  echo "--- spike2 terminals after the run (expect []): $(live_spike2)"
} | sanitize | tee "${out}/summary.txt"
