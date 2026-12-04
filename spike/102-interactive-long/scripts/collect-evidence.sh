#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# collect-evidence.sh — turn the raw captures into sanitized, publishable text.
#
# Reads evidence/raw/ (gitignored: home paths, session ids, account details)
# and writes evidence/<case>.txt. Interactive transcripts keep tool calls,
# tool results, Zeus's text and task events only; account, environment and
# instruction attachments are reduced to their type. Screens drop the Claude
# banner lines (they show the account's plan). Every line goes through
# sanitize (lib.sh). Also records CLI versions and the help lines quoted in
# FINDINGS.md.

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

SPIKE102_GH_LOGIN="$(gh api user --jq .login 2> /dev/null || true)"
export SPIKE102_GH_LOGIN

screen() { # screen FILE [LINES]: non-empty lines, banner removed, tail
  { grep -v '^[[:space:]]*$' "$1" | grep -vE '▐▛|▝▜|▝▝|Claude (Team|Max|Pro|Enterprise)' |
    sed -e 's/▀\{20,\}/▀▀▀/' -e 's/─\{20,\}/───/' | tail -"${2:-25}" | cut -c1-220; } || true
}

(
  set +e +o pipefail
  for c in claude codex opencode hc herdr python3; do
    printf '%s: ' "${c}"
    "${c}" --version 2>&1 | head -1
  done
  printf 'copilot (--no-auto-update): '
  copilot --no-auto-update --version 2>&1 | head -1
  echo
  echo "## help lines quoted in FINDINGS.md"
  claude --help 2>&1 | grep -E -A1 -- '--max-budget-usd|--strict-mcp-config|--permission-mode <mode>|--setting-sources <sources>' | grep -v '^--$'
  codex exec --help 2>&1 | grep -E -A1 -- '--ephemeral|--trust$|--ignore-user-config' | grep -v '^--$'
  copilot --no-auto-update --help 2>&1 | grep -E -A3 -- '--no-auto-update$|--max-ai-credits|--disable-mcp-server' | grep -v '^--$'
  copilot --no-auto-update help limits 2>&1 | grep -E -- '--max-ai-credits <credits>'
  copilot --no-auto-update help permissions 2>&1 | grep -E '^    (shell|write|read|memory|<mcp-server-name>|url)\('
  copilot --no-auto-update help environment 2>&1 | grep -E 'COPILOT_(AUTO_UPDATE|PLUGIN_DIR_ONLY)`:' | cut -c1-260
  hc run --help 2>&1 | grep -E -- '--bg |--no-notify|--outlive-parent'
  hc interrupt --help 2>&1 | head -1
  echo
  echo "## clocks (python3 time.get_clock_info, macOS clock_gettime(3))"
  python3 -I -c 'import time; print("time.monotonic():", time.get_clock_info("monotonic"))'
  man clock_gettime 2> /dev/null | col -b | grep -A2 -E '^ +CLOCK_(MONOTONIC|UPTIME_RAW)\b' | sed 's/^ *//' | grep -v '^--$'
) | sanitize > "${EVID}/versions.txt" 2>&1

# Interactive Zeus runs.
for dir in "${RAW}"/i1 "${RAW}"/l[0-9]*; do
  [[ -d "${dir}" ]] || continue
  name="$(basename "${dir}")"
  {
    set +e # a missing capture must not stop the collection
    echo "## summary"
    cat "${dir}/summary.txt" 2> /dev/null
    echo
    echo "## argv (Zeus, one per line)"
    cat "${dir}/argv.txt"
    echo
    echo "## hc status timeline (seconds since launch, state, status)"
    awk '!seen[$2 $3 $4 $5]++' "${dir}/status.log" 2> /dev/null | cut -c1-200
    [[ -e "${dir}/interrupt.json" ]] && { echo; echo "## hc interrupt"; cat "${dir}/interrupt.json"; echo; }
    echo
    echo "## what Zeus saw (session transcript)"
    [[ -e "${dir}/transcript.jsonl" ]] && python3 -I "${SPIKE}/scripts/summarize-transcript.py" "${dir}/transcript.jsonl" | grep -v 'ATTACHMENT type=' | cut -c1-400
    echo
    echo "## bridge (MCP server) log"
    [[ -e "${dir}/bridge.log" ]] && python3 -I "${SPIKE}/scripts/summarize-bridge.py" "${dir}/bridge.log"
    for s in "${dir}"/screen-*.txt; do
      [[ -e "${s}" ]] || continue
      echo
      echo "## screen $(basename "${s}" .txt) (Zeus terminal)"
      screen "${s}" 14
    done
  } | sanitize > "${EVID}/${name}.txt"
done

# Deadline runs (bridge --cli).
for c in d0 d1 d2; do
  [[ -d "${RAW}/${c}" ]] || continue
  {
    set +e # a missing capture must not stop the collection
    cat "${RAW}/${c}/timeline.txt"
    echo
    echo "## bridge log"
    python3 -I "${SPIKE}/scripts/summarize-bridge.py" "${RAW}/${c}/bridge.log"
  } | sanitize > "${EVID}/${c}.txt"
done

# Headless runs: summaries were sanitized when written.
for c in x1e p0 p1 m1 m2 k0 k1 k2 k3 k4 k4-attempt1 codex-offline; do
  [[ -e "${RAW}/${c}/summary.txt" ]] || continue
  {
    set +e # a missing capture must not stop the collection
    cat "${RAW}/${c}/summary.txt"
    if [[ -e "${RAW}/${c}/bridge.log" ]]; then
      echo
      echo "## bridge log"
      python3 -I "${SPIKE}/scripts/summarize-bridge.py" "${RAW}/${c}/bridge.log"
    fi
  } | sanitize > "${EVID}/${c}.txt"
done

# Copilot: keep tool events, warnings and the answer; drop account fields.
for c in c1 c2 c2-attempt1 c3; do
  [[ -e "${RAW}/${c}/events.jsonl" ]] || continue
  {
    set +e # a missing capture must not stop the collection
    cat "${RAW}/${c}/summary.txt"
    echo "## argv"
    cat "${RAW}/${c}/argv.txt"
    echo "## events"
    python3 -I - "${RAW}/${c}/events.jsonl" <<'EOF'
import json, sys
text, seen = [], set()
for raw in open(sys.argv[1], encoding="utf-8"):
    raw = raw.strip()
    if not raw.startswith("{"):
        if raw:
            print("NON-JSON:", raw[:300])
        continue
    e = json.loads(raw)
    t = e.get("type") or ""
    d = e.get("data") or {}
    if t == "session.mcp_servers_loaded":
        servers = d.get("servers") or []
        own = [x for x in servers if "spike102" in (x.get("name") or "")]
        # The user's own server names are not published, only counted.
        print(t, json.dumps({"spike_servers": own, "other_servers": len(servers) - len(own)}, ensure_ascii=False)[:600])
        continue
    if t in ("subagent.selected", "session.warning", "session.error", "session.tools_updated", "session.info",
             "tool.execution_start", "tool.execution_complete", "subagent.started", "subagent.completed",
             "subagent.failed", "session.mcp_server_status_changed"):
        line = t + " " + json.dumps(d, ensure_ascii=False)[:600]
        if line not in seen:
            seen.add(line)
            print(line)
    elif t == "assistant.message" and d.get("content"):
        text.append(d["content"])
print("--- answer:")
print("\n".join(text).strip()[:3000])
EOF
    if [[ -e "${RAW}/${c}/bridge.log" ]]; then
      echo "## bridge log"
      python3 -I "${SPIKE}/scripts/summarize-bridge.py" "${RAW}/${c}/bridge.log"
    fi
  } | sanitize > "${EVID}/copilot-${c}.txt"
done

# Spike #92 x1, run as is: its capture and screens were copied to raw/x1-spike92/.
if [[ -d "${RAW}/x1-spike92" ]]; then
  {
    set +e # a missing capture must not stop the collection
    cat "${RAW}/x1-spike92/run.txt" 2> /dev/null
    for s in "${RAW}"/x1-spike92/screen-*.txt; do
      [[ -e "${s}" ]] || continue
      echo
      echo "## $(basename "${s}" .txt) (Codex terminal, saved by the #92 bridge)"
      screen "${s}" 30
    done
    if [[ -e "${RAW}/x1-spike92/bridge-outcomes.jsonl" ]]; then
      echo
      echo "## #92 bridge outcome"
      cat "${RAW}/x1-spike92/bridge-outcomes.jsonl"
    fi
  } | sanitize > "${EVID}/x1-spike92.txt"
fi

# Host power log around spike #92's deadline overrun: time, event and reason
# only (no hardware, driver or battery details).
pmset -g log 2> /dev/null | python3 -I -c '
import re, sys
for line in sys.stdin:
    m = re.match(r"(2026-12-02 07:(?:4[5-9]|5[0-9]):\d\d [+-]\d{4}) (Sleep|Wake|DarkWake) {2,}(.*)", line)
    if not m:
        continue
    stamp, event, rest = m.groups()
    why = re.search(r"due to \x27([^\x27]+)\x27", rest)
    print(stamp, event, why.group(1) if why else rest.split(" [")[0].split(" :")[0].strip())
' > "${EVID}/pmset-spike92-window.txt" || true

# claude plugin validate (offline), the lines FINDINGS.md quotes.
"${SPIKE}/scripts/plugin-mcp.sh" validate 2>&1 |
  grep -E 'Validating plugin manifest|mcpServers:|agents:|Validation passed|Found [0-9]+ warning' > "${EVID}/plugin-validate.txt" || true

# Every delegation outcome of this spike.
grep '"event": "delegate_outcome"' "${BRIDGE_LOG}" | python3 -I -c '
import json, sys
for line in sys.stdin:
    e = json.loads(line)
    keep = {k: e.get(k) for k in ("tag", "mode", "job", "harness", "status", "verdict", "late_verdict", "elapsed_s",
                                  "overrun_s", "watchdog_fired", "pauses", "result_file", "error") if e.get(k) not in (None, [], False, "")}
    print(json.dumps(keep))' | sanitize > "${EVID}/bridge-outcomes.jsonl" || true
ls "${EVID}"
