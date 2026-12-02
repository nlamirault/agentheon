#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# plugin-mcp.sh — the tool name Claude Code gives the delegate server when it
# ships in a plugin's .mcp.json (issue #102, AC7). plugin-mcp/.mcp.json
# declares the same bridge twice: `spike102` (path relative to the repository
# root) and `spike102root` (path through ${CLAUDE_PLUGIN_ROOT}).
#
#   plugin-mcp.sh validate   # claude plugin validate (offline)
#   plugin-mcp.sh m1         # --strict-mcp-config: are plugin servers loaded at all?
#   plugin-mcp.sh m2         # --safe-mode instead (documented to disable the user's
#                            # MCP servers): does the --plugin-dir server load?
#
# Each live case is one `claude -p` turn on haiku that asks Zeus to list its
# tools; the evidence is the init event (mcp_servers, tools), not the answer.

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: plugin-mcp.sh <validate|m1|m2>}"
if [[ "${case_id}" == validate ]]; then
  claude plugin validate "${PLUGIN_MCP}" 2>&1 | sanitize
  claude plugin validate "${PLUGIN}" 2>&1 | sanitize
  exit 0
fi
case "${case_id}" in
  m1) isolation=(--strict-mcp-config) ;;
  m2) isolation=(--safe-mode) ;;
  *) echo "unknown case: ${case_id}" >&2; exit 2 ;;
esac

out="${RAW}/${case_id}"
mkdir -p "${out}"
cmd=(
  env "SPIKE102_TAG=${case_id}"
  claude -p
  --plugin-dir "${PLUGIN_MCP}"
  --agent "${PLUGIN_MCP_NAME}:zeus"
  --model "${CLAUDE_MODEL}"
  --setting-sources project
  "${isolation[@]}"
  --permission-prompts none
  --no-session-persistence
  --max-budget-usd 0.2
  --output-format stream-json --verbose
  -- "List your tools."
)
printf '%s\n' "${cmd[@]}" > "${out}/argv.txt"
hc run --name "spike2-claude-${case_id}" --cwd "${ROOT}" --no-notify --rm --timeout 300 \
  "$(hc_quote "${cmd[@]}") > $(printf '%q' "${out}/stream.jsonl") 2>&1" || true
# Only the spike's own servers and tools are published; anything else is counted.
python3 -I - "${out}/stream.jsonl" <<'EOF' | sanitize | tee "${out}/summary.txt"
import json, sys
for raw in open(sys.argv[1], encoding="utf-8"):
    if not raw.startswith("{"):
        continue
    e = json.loads(raw)
    if e.get("type") == "system" and e.get("subtype") == "init":
        servers = e.get("mcp_servers") or []
        own = [s for s in servers if "spike102" in s.get("name", "")]
        print("INIT plugins:", [p.get("name") for p in e.get("plugins") or [] if "spike102" in p.get("name", "")],
              "+", len([p for p in e.get("plugins") or [] if "spike102" not in p.get("name", "")]), "other plugins")
        print("INIT spike mcp_servers:", own, "+", len(servers) - len(own), "other servers")
        tools = e.get("tools") or []
        print("INIT tools:", [t for t in tools if not t.startswith("mcp__") or "spike102" in t],
              "+", len([t for t in tools if t.startswith("mcp__") and "spike102" not in t]), "other MCP tools")
        print("INIT agent:", e.get("agent"), "model:", e.get("model"), "permissionMode:", e.get("permissionMode"))
    elif e.get("type") == "result":
        print("RESULT text:", (e.get("result") or "").replace("\n", " | ")[:400])
        print("RESULT cost:", e.get("total_cost_usd"))
EOF
reap_watchdogs
echo "spike2 terminals after the run (expect []): $(live_spike2)" | tee -a "${out}/summary.txt"
