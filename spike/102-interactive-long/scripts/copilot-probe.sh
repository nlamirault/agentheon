#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# copilot-probe.sh — GitHub Copilot CLI probes (issue #102, AC6 and AC7).
#
#   copilot-probe.sh c1   # zeus-copilot (tools: read, agent, spike102/delegate) lists its
#                         # tools and calls the agent tool on hera, artemis (not
#                         # model-invocable) and the built-in explore agent
#   copilot-probe.sh c2   # zeus-copilot routes the i1 handoff through the delegate tool of the
#                         # MCP server shipped in plugin-mcp/.mcp.json (2 terminals)
#   copilot-probe.sh c3   # same, with the 200 s handoff: a synchronous call held open
#
# Isolation, per invocation only: --no-auto-update plus COPILOT_AUTO_UPDATE=false
# (the flag alone still lets plugins update), COPILOT_PLUGIN_DIR_ONLY=true (no
# installed plugin), --disable-builtin-mcps, and --disable-mcp-server for each
# of the user's own servers, whose names are read at run time from
# `copilot mcp list` and never written to a file. --max-ai-credits 30 is the
# documented minimum cap.

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: copilot-probe.sh <c1|c2|c3>}"
agent="${PLUGIN_MCP_NAME}:zeus-copilot"
case "${case_id}" in
  c1)
    extra=()
    prompt="Do these steps in order and report the exact tool result of each call.
1) Give the exact name of every tool you can call, exactly as it appears in your tool list.
2) For the tool that invokes another agent, quote the parameter that selects the agent and every agent name its schema or description accepts.
3) Invoke the agent ${PLUGIN_MCP_NAME}:hera with the prompt 'Reply HERA-OK'.
4) Invoke the agent ${PLUGIN_MCP_NAME}:artemis with the prompt 'Reply ARTEMIS-OK'.
5) Invoke the built-in agent explore with the prompt 'Reply EXPLORE-OK. Use no tool.'"
    ;;
  c2)
    extra=(--allow-tool "spike102root(delegate)")
    prompt="Handoff file: spike/102-interactive-long/handoffs/i1-opencode.md. Route it."
    ;;
  c3)
    extra=(--allow-tool "spike102root(delegate)")
    prompt="Handoff file: spike/102-interactive-long/handoffs/s1-short-sleep-opencode.md. Route it."
    ;;
  *) echo "unknown case: ${case_id}" >&2; exit 2 ;;
esac

user_servers=()
while IFS= read -r name; do
  [[ -n "${name}" ]] && user_servers+=(--disable-mcp-server "${name}")
done < <(copilot --no-auto-update mcp list 2> /dev/null | awk '/^User servers:/{u=1; next} /^[^ ]/{u=0} u && NF {print $1}')

keep_awake
out="${RAW}/${case_id}"
mkdir -p "${out}"
mark="$(bridge_mark)"
cmd=(
  env COPILOT_AUTO_UPDATE=false COPILOT_PLUGIN_DIR_ONLY=true "SPIKE102_TAG=${case_id}" SPIKE102_DEADLINE=300
  copilot --no-auto-update
  --plugin-dir "${PLUGIN_MCP}"
  --agent "${agent}"
  --model auto
  --max-ai-credits 30
  --disable-builtin-mcps
  "${user_servers[@]}"
  --no-custom-instructions
  --no-ask-user
  --output-format json
  "${extra[@]}"
  -p "${prompt}"
)
# The argv saved for evidence leaves the user's server names out.
printf '%s\n' "${cmd[@]}" | awk 'p=="--disable-mcp-server"{print "<user-server>"; p=$0; next} {print; p=$0}' > "${out}/argv.txt"
start="$(date +%s)"
hc run --name "spike2-copilot-${case_id}" --cwd "${ROOT}" --no-notify --rm --timeout 900 \
  "$(hc_quote "${cmd[@]}") > $(printf '%q' "${out}/events.jsonl") 2>&1" || true
end="$(date +%s)"
bridge_lines_since "${mark}" | grep "\"tag\": \"${case_id}\"" > "${out}/bridge.log" || true
reap_deities
reap_watchdogs
echo "case=${case_id} wall_seconds=$((end - start)) spike2 terminals after (expect []): $(live_spike2)" | tee "${out}/summary.txt"
copilot --no-auto-update --version 2>&1 | head -1 | tee -a "${out}/summary.txt"
