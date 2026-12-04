#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0
"""Summarize the bridge.log lines of one case (see bridge/delegate_mcp.py).

Prints, with seconds since the bridge started (CLOCK_MONOTONIC): every MCP
message the caller sent (method, id, whether it carried a progress token),
cancellations, progress notifications sent, pauses, subprocess timeouts, the
job start and the delegation outcome. Plain hc calls are only counted.

Usage: python3 -I summarize-bridge.py <bridge.log>
"""

import json
import sys
from collections import Counter


def main(path):
    rows = [json.loads(line) for line in open(path, encoding="utf-8") if line.strip()]
    if not rows:
        print("(no bridge lines)")
        return
    start = rows[0]["mono"]
    hc_calls = Counter()
    progress = []
    for row in rows:
        at = f"{row['mono'] - start:7.1f}s"
        event = row["event"]
        if event == "hc":
            hc_calls[row["args"][0]] += 1
        elif event == "progress_out":
            progress.append(row["progress"])
        elif event == "rpc_in":
            extra = f" arguments={json.dumps(row['arguments'])}" if row.get("arguments") else ""
            print(f"{at} rpc_in {row['method']} id={row['id']} progressToken={row['has_progress_token']}{extra}")
        elif event == "rpc_out":
            print(f"{at} rpc_out id={row['id']} is_error={row['is_error']}")
        elif event == "bridge_start":
            print(f"{at} bridge_start mode={row['mode']} deadline_s={row['deadline_s']} "
                  f"progress_every_s={row['progress_every_s']} python_monotonic={row['clock_monotonic']}")
        elif event == "job_start":
            print(f"{at} job_start {row['deity']} on {row['harness']} terminal={row['terminal']} deadline_s={row['deadline_s']}")
        elif event == "delegate_outcome":
            keep = {k: row.get(k) for k in ("status", "verdict", "late_verdict", "elapsed_s", "elapsed_uptime_s",
                                            "elapsed_wall_s", "overrun_s", "watchdog_fired", "pauses", "error")
                    if row.get(k) not in (None, [], False)}
            print(f"{at} delegate_outcome {json.dumps(keep)}")
        elif event in ("cancel_received", "response_suppressed", "pause", "hc_timeout", "watchdog_start",
                       "stdin_closed", "tool_exception"):
            keep = {k: v for k, v in row.items() if k not in ("wall", "mono", "uptime", "pid", "tag", "mode", "event")}
            print(f"{at} {event} {json.dumps(keep)}")
    if progress:
        print(f"progress notifications sent: {len(progress)} (at elapsed {progress[0]} s ... {progress[-1]} s)")
    print("hc calls:", dict(hc_calls))


if __name__ == "__main__":
    main(sys.argv[1])
