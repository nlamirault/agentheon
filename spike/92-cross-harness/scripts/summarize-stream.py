#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0
"""Summarize a `claude -p --output-format stream-json --verbose` capture.

Prints, in order: the init event (model, agent, tools, agents, skills), every
tool call with the subagent that made it (parent_tool_use_id), every tool
result that is an error, and the final result event (cost, duration, text).

Usage: python3 -I summarize-stream.py <capture.jsonl>
"""

import json
import sys


def short(value, limit=220):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
    text = text.replace("\n", " ")
    return text if len(text) <= limit else text[:limit] + "…"


def main(path):
    ids = {}
    with open(path, encoding="utf-8") as handle:
        for raw in handle:
            raw = raw.strip()
            if not raw.startswith("{"):
                if raw:
                    print("NON-JSON:", short(raw))
                continue
            event = json.loads(raw)
            kind = event.get("type")
            parent = event.get("parent_tool_use_id")
            who = ids.get(parent, "main") if parent else "main"
            if kind == "system" and event.get("subtype") == "init":
                print("INIT model:", event.get("model"))
                print("INIT tools:", event.get("tools"))
                print("INIT agents:", event.get("agents"))
                print("INIT skills:", event.get("skills"))
                print("INIT mcp_servers:", event.get("mcp_servers"))
                print("INIT permissionMode:", event.get("permissionMode"))
            elif kind == "assistant":
                for block in event.get("message", {}).get("content", []):
                    if block.get("type") == "tool_use":
                        name = block.get("name")
                        args = block.get("input", {})
                        label = args.get("subagent_type") or args.get("skill") or ""
                        ids[block.get("id")] = f"{name}:{label}" if label else name
                        print(f"TOOL_USE [{who}] {name} {short(args)}")
                    elif block.get("type") == "text" and block.get("text", "").strip():
                        print(f"TEXT [{who}] {short(block['text'])}")
            elif kind == "user":
                content = event.get("message", {}).get("content", [])
                if isinstance(content, list):
                    for block in content:
                        if block.get("type") == "tool_result":
                            body = block.get("content")
                            flag = "ERROR" if block.get("is_error") else "ok"
                            caller = ids.get(block.get("tool_use_id"), "?")
                            print(f"TOOL_RESULT [{who}] ({caller}) {flag}: {short(body)}")
            elif kind == "result":
                print("RESULT subtype:", event.get("subtype"), "is_error:", event.get("is_error"))
                print("RESULT duration_ms:", event.get("duration_ms"), "num_turns:", event.get("num_turns"))
                print("RESULT total_cost_usd:", event.get("total_cost_usd"))
                print("RESULT text:", short(event.get("result", ""), 600))


if __name__ == "__main__":
    main(sys.argv[1])
