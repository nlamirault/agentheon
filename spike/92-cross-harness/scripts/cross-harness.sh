#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# cross-harness.sh — Claude Zeus -> delegate() MCP bridge -> Herdr Core -> deity
# in another harness, result returned in a file (issue #92, AC3).
#
# Zeus is the plugin agent (tools: Read, Agent(hera), mcp__spike92__delegate),
# started with `claude -p` in a Herdr Core terminal named spike92-zeus-<case>.
# The bridge (bridge/delegate_mcp.py, loaded with --mcp-config) starts the
# deity in a child terminal spike92-<harness>-<deity>, waits for the verdict
# file, and kills and removes that terminal.
#
#   cross-harness.sh x1   # Zeus -> Codex Artemis   (handoffs/x1-codex.md)
#   cross-harness.sh x3   # Zeus -> OpenCode Artemis, PASS (handoffs/x3-opencode.md)
#   cross-harness.sh x4   # Zeus -> OpenCode Artemis, FAIL control
#
# Optional: SPIKE92_DEADLINE (seconds the bridge waits for a verdict, default 300).

# shellcheck source=spike/92-cross-harness/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: cross-harness.sh <x1|x3|x4>}"
case "${case_id}" in
  x1) handoff="spike/92-cross-harness/handoffs/x1-codex.md" ;;
  x3) handoff="spike/92-cross-harness/handoffs/x3-opencode.md" ;;
  x4) handoff="spike/92-cross-harness/handoffs/x4-opencode-fail.md" ;;
  *) echo "unknown case: ${case_id}" >&2; exit 2 ;;
esac

out="${RAW}/zeus-${case_id}.jsonl"
cmd=(
  env CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1 MCP_TOOL_TIMEOUT=900000
  "SPIKE92_DEADLINE=${SPIKE92_DEADLINE:-300}"
  claude -p
  --plugin-dir "${PLUGIN}"
  --agent "${PLUGIN_NAME}:zeus"
  --model "${CLAUDE_MODEL}"
  --setting-sources project
  --mcp-config "${SPIKE}/bridge/mcp.json"
  --strict-mcp-config
  --allowedTools "mcp__spike92__delegate"
  --permission-prompts none
  --no-session-persistence
  --max-budget-usd 1
  --output-format stream-json --verbose
  -- "Handoff file: ${handoff}. Route it."
)

start="$(date +%s)"
hc run --name "spike92-zeus-${case_id}" --cwd "${ROOT}" --no-notify --rm --timeout 1200 \
  "$(hc_quote "${cmd[@]}") > $(printf '%q' "${out}") 2>&1" || true
end="$(date +%s)"
echo "case=${case_id} wall_seconds=$((end - start)) capture=${out#"${SPIKE}/"}"
python3 -I "${SPIKE}/scripts/summarize-stream.py" "${out}" | sanitize
echo "--- live spike92 terminals after the run (expect none):"
hc ls --all --json | python3 -I -c 'import json,sys; print([t.get("name") for t in json.load(sys.stdin)["terminals"] if (t.get("name") or "").startswith("spike92")])'
