#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0
"""Summarize an interactive Claude Code session transcript (<session-id>.jsonl).

Prints, with seconds since the first entry: every tool call, every tool
result (shortened, ERROR when is_error), assistant text, and system or
attachment entries such as task notifications. This is what Zeus saw.

Usage: python3 -I summarize-transcript.py <transcript.jsonl>
"""

import json
import sys
from datetime import datetime


# Attachment types whose body is shown; any other is shown as its type only.
SHOWN_ATTACHMENTS = {"deferred_tools_delta", "mcp_instructions_delta", "task_notification", "queued_command",
                     "task_status", "background_task", "mcp_task"}


def short(value, limit=260):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
    text = text.replace("\n", " ")
    return text if len(text) <= limit else text[:limit] + "…"


def when(entry, start):
    stamp = entry.get("timestamp")
    if not stamp:
        return "   ?"
    moment = datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()
    return f"{moment - start:6.1f}s"


def main(path):
    entries = [json.loads(line) for line in open(path, encoding="utf-8") if line.strip().startswith("{")]
    stamps = [e["timestamp"] for e in entries if e.get("timestamp")]
    start = datetime.fromisoformat(stamps[0].replace("Z", "+00:00")).timestamp() if stamps else 0
    names = {}
    for entry in entries:
        kind = entry.get("type")
        at = when(entry, start)
        message = entry.get("message") or {}
        content = message.get("content")
        if kind == "assistant" and isinstance(content, list):
            for block in content:
                if block.get("type") == "tool_use":
                    names[block.get("id")] = block.get("name")
                    print(f"{at} TOOL_USE {block.get('name')} {short(block.get('input'))}")
                elif block.get("type") == "text" and block.get("text", "").strip():
                    print(f"{at} TEXT {short(block['text'])}")
        elif kind == "user":
            if isinstance(content, list):
                for block in content:
                    if block.get("type") == "tool_result":
                        flag = "ERROR" if block.get("is_error") else "ok"
                        print(f"{at} TOOL_RESULT ({names.get(block.get('tool_use_id'), '?')}) {flag}: {short(block.get('content'))}")
                    elif block.get("type") == "text":
                        print(f"{at} USER {short(block.get('text'))}")
            elif isinstance(content, str):
                print(f"{at} USER {short(content)}")
        elif kind == "attachment":
            body = entry.get("attachment") or {}
            # Account, environment and instruction attachments are never
            # printed: they hold the user's identity and private files.
            if body.get("type") == "mcp_instructions_delta":
                # Servers that are not the spike's are counted, not named.
                added = body.get("addedNames") or []
                own = [n for n in added if "spike102" in n]
                print(f"{at} ATTACHMENT mcp_instructions_delta: spike servers {own}, other servers {len(added) - len(own)}")
            elif body.get("type") in SHOWN_ATTACHMENTS:
                print(f"{at} ATTACHMENT {short(body)}")
            else:
                print(f"{at} ATTACHMENT type={body.get('type')}")
        elif kind in ("system", "progress"):
            body = entry.get("content") or entry.get("data") or entry.get("subtype")
            print(f"{at} {kind.upper()} {short(body)}")


if __name__ == "__main__":
    main(sys.argv[1])
