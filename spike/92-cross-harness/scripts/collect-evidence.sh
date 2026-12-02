#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# collect-evidence.sh — turn the raw captures into sanitized, publishable text.
#
# Reads evidence/raw/ (gitignored: it holds home paths and session ids) and
# writes evidence/*.txt with every home path and the account name replaced.
# Also records the exact CLI versions and the help lines FINDINGS.md quotes.

# shellcheck source=spike/92-cross-harness/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

summ() { python3 -I "${SPIKE}/scripts/summarize-stream.py" "$1"; }
oc() { python3 -I "${SPIKE}/scripts/summarize-opencode.py" "$1"; }

(
  # Several probes exit non-zero on purpose (herdr has no server running).
  set +e +o pipefail
  for c in claude codex copilot grok opencode hermes herdr hc; do
    printf '%s: ' "${c}"
    "${c}" --version 2>&1 | head -1
  done
  echo
  echo "## herdr status / agent list / integration status"
  herdr status 2>&1 | sed -n '1,12p'
  herdr agent list 2>&1 | head -2
  herdr integration status 2>&1 | grep -E '^(claude|codex|copilot|grok|opencode|hermes):'
  echo
  echo "## help lines quoted in FINDINGS.md"
  claude --help 2>&1 | grep -E -- '--agent <agent>|--plugin-dir <path>|--permission-prompts|--setting-sources' || true
  herdr agent start --help 2>&1 | grep -E 'Usage:|--pane <ID>|must be at its interactive' || true
  codex --help 2>&1 | grep -E -- '-p, --profile|--no-daemon|-s, --sandbox' || true
  copilot --help 2>&1 | grep -E -- '--agent <agent>|--plugin-dir <directory>|--available-tools|--excluded-tools' || true
  grok --help 2>&1 | grep -E -- '--agent <NAME>|--tools <TOOLS>|--disallowed-tools' || true
  opencode run --help 2>&1 | grep -E -- '--agent string|--standalone' || true
  hermes --help 2>&1 | grep -E -- '-t TOOLSETS|hermes -p <profile>' || true
  hermes profile list 2>&1 | head -4
) | sanitize > "${EVID}/versions.txt" 2>&1

for f in "${RAW}"/claude-c*.jsonl "${RAW}"/zeus-x*.jsonl; do
  [[ -e "${f}" ]] || continue
  summ "${f}" | sanitize > "${EVID}/$(basename "${f}" .jsonl).txt"
done
for c in o1 o2 o3; do
  [[ -e "${RAW}/${c}.log" ]] && oc "${RAW}/${c}.log" | sanitize > "${EVID}/opencode-${c}.txt"
done
for c in g1 g2 g3 p1; do
  [[ -e "${RAW}/${c}.log" ]] || continue
  python3 -I - "${RAW}/${c}.log" <<'EOF' | sanitize > "${EVID}/live-${c}.txt"
import json, sys
text, events = [], []
for raw in open(sys.argv[1], encoding="utf-8"):
    raw = raw.strip()
    if not raw.startswith("{"):
        continue
    e = json.loads(raw)
    t = e.get("type") or ""
    if t == "text":
        text.append(e.get("data", ""))
    elif t == "available_commands":
        # MCP tools are named <server>__<tool>; keep counts only, so the
        # user's own MCP servers are not published.
        tools = e.get("tools") or []
        builtin = [x for x in tools if "__" not in x]
        mcp = [x for x in tools if "__" in x]
        servers = {x.split("__")[0] for x in mcp}
        writes = [x for x in mcp if any(w in x for w in ("write", "create", "update", "delete"))]
        events.append(
            f"available tools: {json.dumps(builtin)} + {len(mcp)} MCP tools from "
            f"{len(servers)} user-configured servers ({len(writes)} named write/create/update/delete)"
        )
    elif t in ("tool_call", "tool_call_update"):
        events.append(t + " " + json.dumps({k: e.get(k) for k in ("toolName", "status", "rawInput", "content") if e.get(k)})[:400])
    elif t in ("subagent.selected", "session.warning", "session.error", "session.tools_updated"):
        events.append(t + " " + json.dumps(e.get("data"))[:400])
    elif t == "assistant.message" and e.get("data", {}).get("content"):
        text.append(e["data"]["content"])
print("\n".join(dict.fromkeys(events)))
print("--- answer:")
print("".join(text).strip())
EOF
done
[[ -e "${RAW}/codex-offline.txt" ]] && sanitize < "${RAW}/codex-offline.txt" > "${EVID}/codex-offline.txt"
for f in "${RAW}"/screen-*.txt; do
  [[ -e "${f}" ]] || continue
  grep -v '^[[:space:]]*$' "${f}" | sed -e 's/▀\{20,\}/▀▀▀/' | tail -40 | sanitize > "${EVID}/$(basename "${f}")"
done
grep '"event": "delegate"' "${RAW}/bridge.log" | sanitize > "${EVID}/bridge-outcomes.jsonl" || true
ls "${EVID}"
