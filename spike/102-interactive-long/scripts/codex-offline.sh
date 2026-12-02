#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# codex-offline.sh — what Codex would expose for the delegate MCP server, with
# no model call (issue #102, AC7 for Codex). `codex debug prompt-input`
# renders the exact model input. The server is passed per invocation with -c
# mcp_servers.spike102.*; nothing is written to the user's Codex config.

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

out="${RAW}/codex-offline"
mkdir -p "${out}"
cd "${ROOT}"
codex debug prompt-input \
  -c 'mcp_servers.spike102.command="python3"' \
  -c 'mcp_servers.spike102.args=["-I", "spike/102-interactive-long/bridge/delegate_mcp.py"]' \
  -c 'mcp_servers.spike102.env={SPIKE102_TAG="codex-offline"}' \
  "Reply OK" > "${out}/prompt-input.json" 2> "${out}/stderr.txt" || true
python3 -I - "${out}/prompt-input.json" <<'EOF' | sanitize | tee "${out}/summary.txt"
import json, re, sys
text = open(sys.argv[1], encoding="utf-8").read()
names = sorted(set(re.findall(r'"name"\s*:\s*"([^"]*(?:spike102|delegate)[^"]*)"', text)))
print("tool names mentioning spike102/delegate:", names)
for m in sorted(set(re.findall(r"mcp__[A-Za-z0-9_-]+", text))):
    if "spike102" in m:
        print("mcp-style name:", m)
for m in re.finditer(r"spike102", text):
    print("context:", text[max(0, m.start() - 120): m.end() + 120].replace("\n", " "))
    break
EOF
grep '"tag": "codex-offline"' "${BRIDGE_LOG}" | python3 -I -c '
import json, sys
for line in sys.stdin:
    e = json.loads(line)
    if e["event"] in ("bridge_start", "rpc_in"):
        print("bridge:", e["event"], e.get("method"))' | tee -a "${out}/summary.txt" || true
