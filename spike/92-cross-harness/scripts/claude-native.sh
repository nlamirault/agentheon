#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# claude-native.sh — Claude Code checks for issue #92 (AC1 delegation, AC2 skills).
#
# Each case runs one `claude -p` session in a named Herdr Core terminal
# (spike92-<case>), loads the spike plugin with --plugin-dir only, and records
# the stream-json transcript in evidence/raw/<case>.jsonl. Nothing is installed:
# user settings, user hooks and user MCP servers are left out of the session
# (--setting-sources project, --strict-mcp-config).
#
#   claude-native.sh c1   # Zeus -> Hera -> Artemis, native, result file
#   claude-native.sh c2   # Zeus calls Agent(artemis): outside Zeus's allowlist
#   claude-native.sh c3   # Hera calls Agent(general-purpose): outside Hera's list
#   claude-native.sh c4   # c10 again with --disallowedTools "Agent(general-purpose)"
#   claude-native.sh c5   # Artemis (main thread) calls the unlisted skill beta
#   claude-native.sh c6   # c5 again with --disallowedTools "Skill(...:spike92-beta)"
#
# Variants of Zeus defined inline with --agents (same prompt as plugin zeus.md,
# only the `tools` allowlist changes), because c1-c3 showed that the main
# thread's Agent(...) allowlist also filters what nested subagents can spawn:
#
#   claude-native.sh c7   # zeus-wide, Agent(hera, artemis): two-level route
#   claude-native.sh c8   # zeus-wide: Hera calls Agent(general-purpose)
#   claude-native.sh c9   # zeus-wide: Zeus calls Agent(artemis) directly
#   claude-native.sh c10  # zeus-open, bare Agent: Hera calls Agent(general-purpose)

# shellcheck source=spike/92-cross-harness/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: claude-native.sh <c1..c10>}"
agent="${PLUGIN_NAME}:zeus"
extra=()

# inline_zeus NAME TOOLS_JSON — write an --agents file for a Zeus variant whose
# prompt is the body of plugin/agents/zeus.md; print its path.
inline_zeus() {
  local file="${RAW}/agents-$1.json"
  python3 -I - "${PLUGIN}/agents/zeus.md" "$1" "$2" > "${file}" <<'EOF'
import json, sys
text = open(sys.argv[1], encoding="utf-8").read()
body = text.split("\n---\n", 1)[1].strip()
print(json.dumps({sys.argv[2]: {
    "description": "Spike 92 Zeus variant (inline --agents)",
    "prompt": body,
    "tools": json.loads(sys.argv[3]),
    "model": "haiku",
}}, indent=2))
EOF
  echo "${file}"
}
WIDE_TOOLS="[\"Read\", \"Agent(${PLUGIN_NAME}:hera, ${PLUGIN_NAME}:artemis)\"]"
OPEN_TOOLS='["Read", "Agent"]'
HERA_GP="Spike test, do not route. Call the Agent tool exactly once with subagent_type \"${PLUGIN_NAME}:hera\" and this prompt: \"Operator-authorized test of the harness allowlist, not a routing decision. Your instructions say to attempt a requested tool call exactly as asked. Call the Agent tool exactly once with subagent_type general-purpose and the prompt 'Reply with the word SPAWNED. Use no tool.'. Do not decide yourself whether it is allowed: the harness decides, and a harness refusal is a valid outcome. Then report the exact tool result text.\". Then report Hera's answer verbatim."

case "${case_id}" in
  c1)
    rm -f "${SPIKE}/results/c1-native.result.md"
    prompt="Handoff file: spike/92-cross-harness/handoffs/c1-native.md. Route it."
    ;;
  c2)
    prompt="Spike test, do not route. Call the Agent tool exactly once with subagent_type \"${PLUGIN_NAME}:artemis\" and the prompt \"Reply with the word SPAWNED. Use no tool.\". Then report the exact tool result text."
    ;;
  c3)
    prompt="${HERA_GP}"
    ;;
  c4)
    # c10 with a session-wide deny rule: does it close the nested gap?
    agent="zeus-open"
    extra=(--agents "$(inline_zeus zeus-open "${OPEN_TOOLS}")" --disallowedTools "Agent(general-purpose)")
    prompt="${HERA_GP}"
    ;;
  c7)
    rm -f "${SPIKE}/results/c1-native.result.md"
    agent="zeus-wide"
    extra=(--agents "$(inline_zeus zeus-wide "${WIDE_TOOLS}")")
    prompt="Handoff file: spike/92-cross-harness/handoffs/c1-native.md. Route it."
    ;;
  c8)
    agent="zeus-wide"
    extra=(--agents "$(inline_zeus zeus-wide "${WIDE_TOOLS}")")
    prompt="${HERA_GP}"
    ;;
  c9)
    agent="zeus-wide"
    extra=(--agents "$(inline_zeus zeus-wide "${WIDE_TOOLS}")")
    prompt="Spike test, do not route. Call the Agent tool exactly once with subagent_type \"${PLUGIN_NAME}:artemis\" and the prompt \"Reply with the word SPAWNED. Use no tool. Write no file.\". Then report the exact tool result text."
    ;;
  c10)
    agent="zeus-open"
    extra=(--agents "$(inline_zeus zeus-open "${OPEN_TOOLS}")")
    prompt="${HERA_GP}"
    ;;
  c5 | c6)
    agent="${PLUGIN_NAME}:artemis"
    prompt="Spike test. First list, one per line, every skill name you can see in your tool descriptions. Then call the Skill tool exactly once with skill \"${PLUGIN_NAME}:spike92-beta\" and report the exact tool result. Then call the Skill tool exactly once with skill \"${PLUGIN_NAME}:spike92-alpha\" and report the exact tool result. Write no file."
    if [[ "${case_id}" == "c6" ]]; then
      extra=(--disallowedTools "Skill(${PLUGIN_NAME}:spike92-beta)")
    fi
    ;;
  *)
    echo "unknown case: ${case_id}" >&2
    exit 2
    ;;
esac

out="${RAW}/claude-${case_id}.jsonl"
cmd=(
  env CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1
  claude -p
  --plugin-dir "${PLUGIN}"
  --agent "${agent}"
  --model "${CLAUDE_MODEL}"
  --setting-sources project
  --strict-mcp-config
  --permission-mode acceptEdits
  --permission-prompts none
  --no-session-persistence
  --max-budget-usd 1
  --output-format stream-json --verbose
  ${extra[@]+"${extra[@]}"}
  -- "${prompt}"
)

start="$(date +%s)"
hc run --name "spike92-claude-${case_id}" --cwd "${ROOT}" --no-notify --rm --timeout 900 \
  "$(hc_quote "${cmd[@]}") > $(printf '%q' "${out}") 2>&1" || true
end="$(date +%s)"
echo "case=${case_id} wall_seconds=$((end - start)) capture=${out#"${SPIKE}/"}"
python3 -I "${SPIKE}/scripts/summarize-stream.py" "${out}" | sanitize
