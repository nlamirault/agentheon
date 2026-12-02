#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# codex-caller.sh — Codex as the CALLER of the delegate MCP server (headless
# `codex exec --json`), to record the tool name Codex gives it and what Codex
# does with a call held open longer than its MCP tool timeout (issue #102,
# AC2 and AC7). The server is passed per invocation with -c mcp_servers.*;
# nothing is written to the user's Codex config.
#
#   codex-caller.sh k0   # delegate_wait on an unknown job: returns at once (tool name)
#   codex-caller.sh k1   # sync delegate of the 200 s handoff, default tool timeout
#   codex-caller.sh k2   # k0, with this server's tools pre-approved
#   codex-caller.sh k3   # k1, with this server's tools pre-approved
#   codex-caller.sh k4   # k3 with the async contract: delegate returns a job,
#                        # then delegate_wait(job, 40) until it is not running
#
# k0 and k1 showed that `codex exec` refuses an MCP call that needs approval
# ("approval policy is never"). k2 and k3 pre-approve the tools of this one
# server for this one run with -c mcp_servers.spike102.default_tools_approval_mode="approve":
# the key is listed by `codex mcp add` and its values (auto, prompt, writes,
# approve) are in the 0.173.0 binary's strings; it is not documented in the
# pages read. It plays the role of Claude's --allowedTools, not a trust override.

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: codex-caller.sh <k0|k1|k2|k3|k4>}"
mode=sync
k0_prompt="Call the delegate_wait tool of the spike102 MCP server once, with job \"none\" and timeout 1. Do not run any shell command. Then reply with the exact name of the tool you called and the exact result."
k1_prompt="Call the delegate tool of the spike102 MCP server once, with deity \"artemis\", harness \"opencode\" and handoff \"spike/102-interactive-long/handoffs/s1-short-sleep-opencode.md\". Do not run any shell command and do not retry. Then reply with the exact name of the tool you called and the exact result or error."
case "${case_id}" in
  k0) prompt="${k0_prompt}" ;;
  k2 | k3 | k4) ;;
  k1) prompt="${k1_prompt}" ;;
  *) echo "unknown case: ${case_id}" >&2; exit 2 ;;
esac

approve=()
case "${case_id}" in
  k2) prompt="${k0_prompt}" approve=(-c 'mcp_servers.spike102.default_tools_approval_mode="approve"') ;;
  k3) prompt="${k1_prompt}" approve=(-c 'mcp_servers.spike102.default_tools_approval_mode="approve"') ;;
  k4)
    mode=async
    approve=(-c 'mcp_servers.spike102.default_tools_approval_mode="approve"')
    prompt="Call the delegate tool of the spike102 MCP server once, with deity \"artemis\", harness \"opencode\" and handoff \"spike/102-interactive-long/handoffs/s1-short-sleep-opencode.md\". It returns a job id. Then call the delegate_wait tool of the same server with that job and timeout 40, again and again, until its status is not running. Do not run any shell command. Then reply with the exact names of the tools you called and the final result."
    ;;
esac

# Codex starts MCP servers without the caller's HC_* variables (k3: the deity
# landed in another Herdr Core scope). k4 passes this session's scope in the
# server's env table; the values stay in raw captures only.
hc_env=""
if [[ "${case_id}" == k4 ]]; then
  for v in HC_SOCKET HC_SCOPE HC_SESSION; do
    [[ -n "${!v:-}" ]] && hc_env+=", ${v}=\"${!v}\""
  done
fi

keep_awake
out="${RAW}/${case_id}"
mkdir -p "${out}"
mark="$(bridge_mark)"
cmd=(
  codex exec --ephemeral --json
  -m "${CODEX_MODEL}"
  -c 'model_reasoning_effort="low"'
  -s read-only
  -c 'mcp_servers.spike102.command="python3"'
  -c 'mcp_servers.spike102.args=["-I", "spike/102-interactive-long/bridge/delegate_mcp.py"]'
  -c "mcp_servers.spike102.env={SPIKE102_TAG=\"${case_id}\", SPIKE102_DEADLINE=\"600\", SPIKE102_MODE=\"${mode}\"${hc_env}}"
  ${approve[@]+"${approve[@]}"}
  "${prompt}"
)
printf '%s\n' "${cmd[@]}" > "${out}/argv.txt"
start="$(date +%s)"
hc run --name "spike2-codex-${case_id}" --cwd "${ROOT}" --no-notify --rm --timeout 900 \
  "$(hc_quote "${cmd[@]}") > $(printf '%q' "${out}/events.jsonl") 2> $(printf '%q' "${out}/stderr.txt")" || true
end="$(date +%s)"
bridge_lines_since "${mark}" | grep "\"tag\": \"${case_id}\"" > "${out}/bridge.log" || true
reap_deities
reap_watchdogs
{
  echo "case=${case_id} wall_seconds=$((end - start))"
  python3 -I - "${out}/events.jsonl" <<'EOF'
import json, sys
for raw in open(sys.argv[1], encoding="utf-8"):
    raw = raw.strip()
    if not raw.startswith("{"):
        continue
    e = json.loads(raw)
    item = e.get("item") or {}
    if item.get("type") == "mcp_tool_call" or e.get("type") in ("turn.completed", "turn.failed", "error"):
        keep = {k: item.get(k) for k in ("type", "server", "tool", "status", "arguments", "error") if item.get(k) is not None}
        if item.get("result"):
            keep["result"] = json.dumps(item["result"])[:300]
        print(e.get("type"), json.dumps(keep or {k: e.get(k) for k in ("usage", "error") if e.get(k)})[:500])
    elif item.get("type") == "agent_message":
        print("agent_message:", (item.get("text") or "")[:400].replace("\n", " | "))
EOF
  echo "bridge rpc_in methods: $(python3 -I -c '
import json, sys
print([json.loads(l).get("method") for l in open(sys.argv[1]) if "\"rpc_in\"" in l])' "${out}/bridge.log")"
  echo "spike2 terminals after the run (expect []): $(live_spike2)"
} | sanitize | tee "${out}/summary.txt"
