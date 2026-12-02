#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0
"""Outer watchdog for one spike #102 delegation.

Started by bridge/delegate_mcp.py in its own process and session, so it keeps
running when the bridge is stopped (kill -STOP), hung or dead. It waits on
CLOCK_MONOTONIC (counts host sleep) until --seconds pass or the --done file
appears. If the deadline passes first, it:

1. writes a JSON marker (--marker) with the clocks and the age of the
   bridge's heartbeat file, which the bridge reads when it runs again;
2. saves the deity terminal's screen (--screen), for diagnosis only;
3. kills and removes the deity terminal (`hc kill`, `hc rm`), each call
   bounded by a timeout. --terminal is the address `hc run --json` returned
   for this job (for example t1g9), never a name another job could reuse.

Usage (normally only from the bridge):
    python3 -I watchdog.py --terminal T --seconds S --heartbeat F --marker F --done F --screen F
"""

import argparse
import json
import subprocess
import time
from pathlib import Path


def mono():
    return time.clock_gettime(time.CLOCK_MONOTONIC)


def clocks():
    uptime = getattr(time, "CLOCK_UPTIME_RAW", time.CLOCK_MONOTONIC)
    return {"wall": round(time.time(), 1), "mono": round(mono(), 1), "uptime": round(time.clock_gettime(uptime), 1)}


def hc(*args, timeout=20):
    try:
        proc = subprocess.run(["hc", *args], capture_output=True, text=True, timeout=timeout)
        return proc.returncode, proc.stdout
    except subprocess.TimeoutExpired:
        return 124, ""


def main():
    parser = argparse.ArgumentParser()
    for flag in ("--terminal", "--heartbeat", "--marker", "--done", "--screen"):
        parser.add_argument(flag, required=True)
    parser.add_argument("--seconds", type=float, required=True)
    args = parser.parse_args()
    done, marker = Path(args.done), Path(args.marker)
    started = mono()
    while mono() - started < args.seconds:
        if done.exists():
            return
        time.sleep(1)
    if done.exists():
        return
    heartbeat_age = None
    try:
        beat = json.loads(Path(args.heartbeat).read_text(encoding="utf-8"))
        heartbeat_age = round(mono() - beat["mono"], 1)
    except (OSError, ValueError, KeyError):
        pass
    rc_read, screen = hc("read", args.terminal, "--lines", "200")
    Path(args.screen).write_text(screen, encoding="utf-8")
    rc_kill, _ = hc("kill", args.terminal)
    rc_rm, _ = hc("rm", args.terminal)
    marker.write_text(json.dumps({
        "event": "watchdog_fired",
        "terminal": args.terminal,
        "after_s": round(mono() - started, 1),
        "bridge_heartbeat_age_s": heartbeat_age,
        "hc_rc": {"read": rc_read, "kill": rc_kill, "rm": rc_rm},
        **clocks(),
    }), encoding="utf-8")


if __name__ == "__main__":
    main()
