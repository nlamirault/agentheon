#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# codex-offline.sh — Codex persona and tool checks with no model call (#92, AC4).
#
# `codex debug prompt-input` renders the exact model-visible input (developer
# messages and the tool list) without sending anything, so each flag set below
# shows what a deity would see: which persona text is injected, and which
# tools remain once shell is disabled or the sandbox is read-only.

# shellcheck source=spike/92-cross-harness/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

persona="${SPIKE}/personas/codex-artemis.md"

inspect() {
  local label="$1"
  shift
  echo "== ${label}: codex debug prompt-input $*"
  # shellcheck disable=SC2016  # the single-quoted text is Python, not shell
  codex debug prompt-input "$@" "hi" | python3 -I -c '
import json, re, sys
items = json.load(sys.stdin)
tools = [i for i in items if i.get("type") == "additional_tools"]
top = [t["name"] for t in tools[0]["tools"][0]["tools"]] if tools else []
exe = [t for t in tools[0]["tools"][0]["tools"] if t["name"] == "exec"] if tools else []
nested = re.findall(r"^### `([^`]+)`", exe[0]["description"], re.M) if exe else []
dev = [i for i in items if i.get("role") == "developer" and i.get("type") == "message"]
first = dev[0]["content"][0]["text"].splitlines()[0][:100] if dev else ""
sandbox = [l.strip() for i in items for c in i.get("content", []) if isinstance(c, dict)
           for l in c.get("text", "").splitlines() if "sandbox" in l.lower()][:2]
print("  top-level tools:", top)
print("  nested tools in exec:", nested)
print("  first developer line:", first)
print("  sandbox lines:", sandbox)
'
}

inspect "default"
inspect "persona file" -c "model_instructions_file=\"${persona}\""
inspect "persona + shell disabled" -c "model_instructions_file=\"${persona}\"" --disable shell_tool
inspect "persona + read-only sandbox" -c "model_instructions_file=\"${persona}\"" -c 'sandbox_mode="read-only"'
