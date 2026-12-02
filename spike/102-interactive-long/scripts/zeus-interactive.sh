#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# zeus-interactive.sh — interactive Claude Zeus (not -p) in a Herdr Core
# terminal, delegating through the spike #102 bridge (issue #102, AC1-AC3).
#
# Zeus is started with `hc run --bg`, prompt in argv, per-invocation flags
# only. The script never types into Zeus: it watches with `hc wait`, `hc get`
# and `hc read`, and takes the verdict from the result file only. If Zeus or
# the bridge never starts (a dialog), it records the screen and stops. The
# only key it ever presses is the interrupt of case l3, after reading the
# screen first.
#
#   zeus-interactive.sh i1   # short gate, default env (plus a --max-budget-usd probe)
#
# The long cases pass --permission-mode manual, as a launcher would: i1 showed
# that Zeus otherwise inherits the account's permission mode (auto mode).
#   zeus-interactive.sh l1   # 600 s task, sync delegate, default env
#   zeus-interactive.sh l2   # 600 s task, sync delegate, MCP_TOOL_TIMEOUT=300000
#   zeus-interactive.sh l3   # 600 s task, sync, auto-background off, interrupt at 180 s
#   zeus-interactive.sh l4   # 600 s task, async delegate + delegate_wait, MCP_TOOL_TIMEOUT=300000

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: zeus-interactive.sh <i1|l1|l2|l3|l4>}"
mode=sync deadline=1500 cap=1500 interrupt_at=0
extra_env=() extra_flags=()
case "${case_id}" in
  i1) handoff=i1-opencode deadline=300 cap=420 extra_flags=(--max-budget-usd 1) ;;
  l1) handoff=l1-long-opencode extra_flags=(--permission-mode manual) ;;
  l2) handoff=l1-long-opencode cap=480 extra_env=(MCP_TOOL_TIMEOUT=300000) extra_flags=(--permission-mode manual) ;;
  l3) handoff=l1-long-opencode cap=300 interrupt_at=180 extra_env=(CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS=0) extra_flags=(--permission-mode manual) ;;
  l4) handoff=l1-long-opencode mode=async extra_env=(MCP_TOOL_TIMEOUT=300000) extra_flags=(--permission-mode manual) ;;
  *) echo "unknown case: ${case_id}" >&2; exit 2 ;;
esac

keep_awake
term="spike2-zeus-${case_id}"
sid="$(uuidgen | tr '[:upper:]' '[:lower:]')"
out="${RAW}/${case_id}"
mkdir -p "${out}"
mark="$(bridge_mark)"
cmd=(
  env "SPIKE102_TAG=${case_id}" "SPIKE102_MODE=${mode}" "SPIKE102_DEADLINE=${deadline}" ${extra_env[@]+"${extra_env[@]}"}
  claude
  --agent "${PLUGIN_NAME}:zeus"
  --plugin-dir "${PLUGIN}"
  --model "${CLAUDE_MODEL}"
  --setting-sources project
  --mcp-config "${SPIKE}/bridge/mcp.json"
  --strict-mcp-config
  --allowedTools "mcp__spike102__delegate mcp__spike102__delegate_wait"
  --session-id "${sid}"
  ${extra_flags[@]+"${extra_flags[@]}"}
  -- "Handoff file: spike/102-interactive-long/handoffs/${handoff}.md. Route it."
)
printf '%s\n' "${cmd[@]}" > "${out}/argv.txt"
echo "${sid}" > "${out}/session-id"

t0="$(date +%s)"
hc run --bg --json --name "${term}" --cwd "${ROOT}" --no-notify -- "${cmd[@]}" > "${out}/run.json"

elapsed() { echo $(($(date +%s) - t0)); }
snap() { hc read "${term}" --lines "${2:-0}" > "${out}/screen-$1.txt" 2>&1 || true; }
snaps=(15 45 90 130 170 240 300 420 540 660 780 900 1020 1200 1380)
next=0 interrupted=0 interrupt_t=0 outcome_t=0 blocker=""
while :; do
  hc wait "${term}" --timeout 15 --json >> "${out}/wait.jsonl" 2>&1 || true
  t="$(elapsed)"
  hc get "${term}" --json 2> /dev/null | python3 -I -c '
import json, sys
d = json.load(sys.stdin)
print(sys.argv[1], d.get("state"), json.dumps(d.get("status")), d.get("exit_code"))' "${t}" >> "${out}/status.log" || true
  while ((next < ${#snaps[@]})) && ((t >= snaps[next])); do
    snap "${snaps[next]}"
    next=$((next + 1))
  done
  since="$(bridge_lines_since "${mark}" | grep "\"tag\": \"${case_id}\"" || true)"
  if ((t >= 60)) && ! grep -q '"method": "initialize"' <<< "${since}"; then
    blocker="bridge never initialized within 60 s (Zeus did not start its MCP servers)"
  fi
  if ((outcome_t == 0)) && grep -q '"event": "delegate_outcome"' <<< "${since}"; then
    outcome_t="${t}"
  fi
  screen="$(hc read "${term}" --lines 0 2> /dev/null || true)"
  if ((interrupt_at > 0 && interrupted == 0 && t >= interrupt_at)); then
    snap "pre-interrupt" 40
    if grep -qiE 'do you want|trust (this|the files)|yes, and|❯ *1\.' "${out}/screen-pre-interrupt.txt"; then
      blocker="a dialog is on screen at the interrupt time; not touched"
    else
      hc interrupt "${term}" --json > "${out}/interrupt.json" 2>&1 || true
      interrupted=1 interrupt_t="${t}"
    fi
  fi
  # Zeus's final line, not an interim mention of it.
  if grep -qE 'ZEUS-RESULT: (PASS|FAIL|NONE)' <<< "${screen}"; then
    grep -q 'ZEUS-RESULT' "${out}/events.log" 2> /dev/null || echo "${t} ZEUS-RESULT on screen" >> "${out}/events.log"
    # Stop once the bridge has an outcome; l2 expects a caller-side timeout
    # with the bridge still running, so it stops on Zeus's answer alone.
    ((outcome_t > 0)) && break
    [[ "${case_id}" == l2 ]] && break
  fi
  ((outcome_t > 0 && t >= outcome_t + 180)) && break
  [[ -n "${blocker}" ]] && break
  ((interrupted == 1 && t >= interrupt_t + 75)) && break
  ((t >= cap)) && break
done

t="$(elapsed)"
snap final 300
hc get "${term}" --json > "${out}/get-final.json" 2>&1 || true
{
  echo "case=${case_id} mode=${mode} wall_seconds=${t} outcome_logged_at=${outcome_t} interrupted_at=${interrupt_t}"
  echo "blocker=${blocker:-none}"
  echo "spike2 terminals before cleanup: $(live_spike2)"
} | tee "${out}/summary.txt"
transcript="$(find "${HOME}/.claude/projects" -maxdepth 2 -name "${sid}.jsonl" 2> /dev/null | head -1)"
[[ -n "${transcript}" ]] && cp "${transcript}" "${out}/transcript.jsonl"
bridge_lines_since "${mark}" > "${out}/bridge.log"

hc kill "${term}" > /dev/null 2>&1 || true
hc rm "${term}" > /dev/null 2>&1 || true
reap_deities
reap_watchdogs
echo "spike2 terminals after cleanup (expect []): $(live_spike2)" | tee -a "${out}/summary.txt"

# The verdict comes from the result file only.
result="$(python3 -I -c '
import json, sys
for line in open(sys.argv[1], encoding="utf-8"):
    e = json.loads(line)
    if e.get("event") == "delegate_outcome":
        print(e["result_file"])' "${out}/bridge.log" | tail -1)"
if [[ -n "${result}" && -e "${ROOT}/${result}" ]]; then
  echo "result file: ${result}" | tee -a "${out}/summary.txt"
  grep -m1 '^# Verdict:' "${ROOT}/${result}" | tee -a "${out}/summary.txt"
else
  echo "result file: none" | tee -a "${out}/summary.txt"
fi
