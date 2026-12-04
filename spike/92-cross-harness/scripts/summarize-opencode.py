#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0
"""Summarize an `opencode run --format json` capture: tool calls and text.

Usage: python3 -I summarize-opencode.py <capture.log>
"""

import json
import sys


def main(path):
    with open(path, encoding="utf-8") as handle:
        for raw in handle:
            raw = raw.strip()
            if not raw.startswith("{"):
                if raw:
                    print("RAW:", raw[:300])
                continue
            event = json.loads(raw)
            part = event.get("part", {})
            if part.get("type") == "tool":
                state = part.get("state", {})
                detail = state.get("error") or state.get("output") or ""
                print(
                    "TOOL", part.get("tool"), state.get("status"),
                    json.dumps(state.get("input"))[:200], "|", str(detail)[:300].replace("\n", " "),
                )
            elif part.get("type") == "text":
                print("TEXT", part.get("text", "")[:900].replace("\n", " "))
            elif event.get("type") == "error":
                print("ERROR", json.dumps(event)[:400])


if __name__ == "__main__":
    main(sys.argv[1])
