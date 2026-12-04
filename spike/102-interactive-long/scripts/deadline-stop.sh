#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# deadline-stop.sh — prove the bridge deadline holds when the bridge itself is
# paused (issue #102, AC4). Runs one delegation with the bridge in --cli mode
# (same job code path as the MCP server), OpenCode Artemis on the short gate,
# and pauses ONLY the bridge's own PID with kill -STOP / kill -CONT. The deity
# and the outer watchdog are separate processes and keep running.
#
#   deadline-stop.sh d0   # control: deadline 120 s, no pause -> done, PASS
#   deadline-stop.sh d1   # deadline 60 s, STOP at 5 s for 120 s -> deadline_exceeded,
#                         # watchdog fired, late verdict flagged, never a silent PASS
#   deadline-stop.sh d2   # deadline 120 s, STOP at 5 s for 30 s -> done, PASS, pause recorded

# shellcheck source=spike/102-interactive-long/scripts/lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case_id="${1:?usage: deadline-stop.sh <d0|d1|d2>}"
case "${case_id}" in
  d0) deadline=120 pause=0 ;;
  d1) deadline=60 pause=120 ;;
  d2) deadline=120 pause=30 ;;
  *) echo "unknown case: ${case_id}" >&2; exit 2 ;;
esac

keep_awake
out="${RAW}/${case_id}"
mkdir -p "${out}"
mark="$(bridge_mark)"
touch "${out}/stamp"
t0="$(date +%s)"
env "SPIKE102_TAG=${case_id}" "SPIKE102_DEADLINE=${deadline}" SPIKE102_WATCHDOG_GRACE=10 \
  python3 -I "${SPIKE}/bridge/delegate_mcp.py" --cli artemis opencode \
  spike/102-interactive-long/handoffs/i1-opencode.md > "${out}/outcome.json" 2> "${out}/stderr.txt" &
pid=$!
# Whatever happens, never leave the bridge stopped.
trap 'kill -CONT "${pid}" 2> /dev/null || true' EXIT
echo "bridge pid=${pid} deadline=${deadline}s pause=${pause}s" | tee "${out}/timeline.txt"
if ((pause > 0)); then
  sleep 5
  kill -STOP "${pid}"
  echo "t=$(($(date +%s) - t0)) kill -STOP; state=$(ps -o stat= -p "${pid}" | tr -d ' ')" | tee -a "${out}/timeline.txt"
  sleep "${pause}"
  echo "t=$(($(date +%s) - t0)) before kill -CONT; state=$(ps -o stat= -p "${pid}" | tr -d ' '); spike2 terminals: $(live_spike2)" | tee -a "${out}/timeline.txt"
  echo "watchdog markers written during this run: $(find "${RAW}/jobs" -name '*.watchdog.json' -newer "${out}/stamp" | sed "s|${RAW}/||" | tr '\n' ' ')" | tee -a "${out}/timeline.txt"
  kill -CONT "${pid}"
  echo "t=$(($(date +%s) - t0)) kill -CONT" | tee -a "${out}/timeline.txt"
fi
rc=0
wait "${pid}" || rc=$?
echo "t=$(($(date +%s) - t0)) bridge exited rc=${rc}" | tee -a "${out}/timeline.txt"
bridge_lines_since "${mark}" | grep "\"tag\": \"${case_id}\"" > "${out}/bridge.log" || true
reap_watchdogs
echo "spike2 terminals after the run (expect []): $(live_spike2)" | tee -a "${out}/timeline.txt"
python3 -I -c '
import json, sys
o = json.load(open(sys.argv[1]))
keys = ("status", "verdict", "late_verdict", "elapsed_s", "elapsed_uptime_s", "elapsed_wall_s", "deadline_s",
        "overrun_s", "reported_after_deadline_s", "watchdog_fired", "pauses", "error")
print(json.dumps({k: o[k] for k in keys if k in o}))
if "watchdog" in o:
    print("watchdog:", json.dumps({k: o["watchdog"].get(k) for k in ("event", "after_s", "bridge_heartbeat_age_s", "hc_rc")}))' "${out}/outcome.json" | tee -a "${out}/timeline.txt"
