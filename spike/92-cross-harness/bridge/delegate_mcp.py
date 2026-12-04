#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0
"""Spike prototype of the #96 delegate() bridge: a stdio MCP server backed by hc.

One tool, `delegate(deity, harness, handoff)`:

1. Checks the request against the spike's roster edges (only deities in the
   caller's `handoffs`), launch table (only known harnesses) and handoff
   directory. Anything else is refused before a process starts.
2. Starts the deity as an interactive agent in a Herdr Core terminal named
   `spike92-<harness>-<deity>` (`hc run --bg --no-notify`), with the handoff
   path and a fresh, unique result file path in its first prompt.
3. Blocks on bounded `hc wait --timeout` calls until the result file holds a
   verdict line, the terminal is `blocked`, or a hard deadline passes. The
   terminal screen is captured to evidence/raw for diagnosis only; the verdict
   is never parsed from it.
4. Parses exactly one `# Verdict: PASS|FAIL` line from the result file, then
   kills and removes the terminal (`hc kill`, `hc rm`) in every case.

Run as an MCP server (stdio, newline-delimited JSON-RPC 2.0):
    python3 -I delegate_mcp.py
Run once from a shell, same code path, for debugging:
    python3 -I delegate_mcp.py --cli <deity> <harness> <handoff-path>

Standard library only. Not production code: no auth, one call at a time.
"""

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

SPIKE = Path(__file__).resolve().parent.parent
ROOT = SPIKE.parent.parent
RAW = SPIKE / "evidence" / "raw"
RESULTS = SPIKE / "results"
HANDOFFS = SPIKE / "handoffs"
LOG = RAW / "bridge.log"

# Roster edges the spike Zeus may delegate to (the real bridge derives these
# from the caller's `handoffs` frontmatter).
CALLER_HANDOFFS = {"zeus": {"hera", "artemis"}}
# Persona file per (deity, harness): what #95 would generate.
PERSONAS = {
    ("artemis", "codex"): SPIKE / "personas" / "codex-artemis.md",
    ("artemis", "opencode"): SPIKE / ".opencode" / "agents" / "artemis.md",
}
CODEX_MODEL = os.environ.get("SPIKE92_CODEX_MODEL", "gpt-6-luna")
DEADLINE_S = int(os.environ.get("SPIKE92_DEADLINE", "300"))
VERDICT_RE = re.compile(r"^# Verdict: (PASS|FAIL)\b")


def log(event, **fields):
    RAW.mkdir(parents=True, exist_ok=True)
    with LOG.open("a", encoding="utf-8") as handle:
        handle.write(json.dumps({"t": round(time.time(), 1), "event": event, **fields}) + "\n")


def hc(*args, timeout=None):
    proc = subprocess.run(["hc", *args], capture_output=True, text=True, timeout=timeout)
    log("hc", args=list(args), rc=proc.returncode, out=proc.stdout[-2000:], err=proc.stderr[-2000:])
    return proc


def launch_codex(persona, prompt):
    argv = [
        "codex", "--no-daemon",
        "-m", CODEX_MODEL,
        "-c", 'model_reasoning_effort="low"',
        "-c", f"model_instructions_file={json.dumps(str(persona))}",
        "-s", "workspace-write",
        "-a", "never",
    ]
    # No trust override: an untrusted checkout shows Codex's folder-trust
    # dialog, which the bridge must surface to a person, never answer.
    return argv + [prompt]


def launch_opencode(persona, prompt):
    # Persona and permissions live in spike/.opencode/agents/<deity>.md. The
    # TUI has no --agent flag and did not honor default_agent reliably (it
    # started as Build in 2 of 3 launches), so the deity runs headless with
    # `opencode run --agent`, and its exit is the completion signal.
    # --standalone keeps the user's background service out.
    return ["opencode", "run", "--standalone", "--agent", persona.stem, prompt]


# harness -> (argv builder, working directory of the deity)
LAUNCH = {"codex": (launch_codex, ROOT), "opencode": (launch_opencode, SPIKE)}


def parse_verdict(path):
    """Return PASS or FAIL when exactly one verdict line names one of them."""
    if not path.exists():
        return None
    hits = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if VERDICT_RE.match(line) and not ("PASS" in line and "FAIL" in line):
            hits.append(VERDICT_RE.match(line).group(1))
    return hits[0] if len(hits) == 1 else None


def status_of(name):
    proc = hc("get", name, "--json")
    try:
        return json.loads(proc.stdout).get("status")
    except (json.JSONDecodeError, AttributeError):
        return None


def delegate(deity, harness, handoff, caller="zeus"):
    started = time.time()
    if deity not in CALLER_HANDOFFS.get(caller, set()):
        return {"error": f"refused: {deity!r} is not in {caller}'s handoffs"}
    if harness not in LAUNCH:
        return {"error": f"refused: harness {harness!r} is not in the launch table"}
    persona = PERSONAS.get((deity, harness))
    if persona is None:
        return {"error": f"refused: no persona for {deity} on {harness}"}
    handoff_path = (ROOT / handoff).resolve()
    if HANDOFFS not in handoff_path.parents or not handoff_path.is_file():
        return {"error": f"refused: handoff must be an existing file under {HANDOFFS.relative_to(ROOT)}"}

    run_id = time.strftime("%Y%m%dT%H%M%S")
    result = RESULTS / f"{handoff_path.stem}.{harness}.{run_id}.result.md"
    result.unlink(missing_ok=True)
    build, cwd = LAUNCH[harness]
    rel_handoff = handoff_path.relative_to(cwd)
    rel_result = result.relative_to(cwd)
    name = f"spike92-{harness}-{deity}"[:32]
    prompt = (
        f"Handoff file: {rel_handoff}. Write your verdict to {rel_result}. "
        "Follow your instructions exactly, then stop."
    )
    argv = build(persona, prompt)
    statuses, error = [], None
    launch = hc("run", "--bg", "--name", name, "--cwd", str(cwd), "--no-notify", "--", *argv)
    if launch.returncode != 0:
        return {"error": f"hc run failed: {launch.stderr.strip()[:300]}"}
    try:
        while time.time() - started < DEADLINE_S:
            if parse_verdict(result):
                break
            waited = time.time()
            hc("wait", name, "--timeout", "15", "--json")
            status = status_of(name)
            if not statuses or statuses[-1] != status:
                statuses.append(status)
            # hc reports {app, state, title} for agents that report status
            # (OSC 7501), and null for programs that report nothing.
            if isinstance(status, dict) and status.get("state") == "blocked":
                error = "terminal blocked (dialog or permission prompt); not answered"
                break
            if time.time() - waited < 2 and not parse_verdict(result):
                # wait returned at once (idle, or no agent status): the result
                # file is the completion signal, so check it again shortly.
                time.sleep(5)
        else:
            error = f"no verdict in {rel_result} after {DEADLINE_S}s"
    finally:
        screen = hc("read", name, "--lines", "120")
        (RAW / f"screen-{name}-{run_id}.txt").write_text(screen.stdout, encoding="utf-8")
        hc("kill", name)
        hc("rm", name)
    verdict = parse_verdict(result)
    outcome = {
        "deity": deity,
        "harness": harness,
        "verdict": verdict or "NONE",
        "result_file": str(result.relative_to(ROOT)),
        "result_exists": result.exists(),
        "elapsed_s": round(time.time() - started, 1),
        "hc_statuses_seen": statuses,
        "terminal": name,
    }
    if error and not verdict:
        outcome["error"] = error
    log("delegate", **outcome)
    return outcome


TOOL = {
    "name": "delegate",
    "description": (
        "Start a deity in another harness through Herdr Core and wait for its "
        "verdict. Returns the verdict parsed from the deity's result file."
    ),
    "inputSchema": {
        "type": "object",
        "properties": {
            "deity": {"type": "string", "description": "Roster slug, e.g. artemis"},
            "harness": {"type": "string", "description": "Target harness, e.g. codex"},
            "handoff": {"type": "string", "description": "Handoff file path, relative to the repository root"},
        },
        "required": ["deity", "harness", "handoff"],
    },
}


def reply(msg_id, result=None, error=None):
    body = {"jsonrpc": "2.0", "id": msg_id}
    if error is not None:
        body["error"] = error
    else:
        body["result"] = result
    sys.stdout.write(json.dumps(body) + "\n")
    sys.stdout.flush()


def serve():
    for raw in sys.stdin:
        raw = raw.strip()
        if not raw:
            continue
        msg = json.loads(raw)
        method, msg_id = msg.get("method"), msg.get("id")
        log("rpc", method=method)
        if msg_id is None:
            continue  # notification (e.g. notifications/initialized)
        if method == "initialize":
            version = msg.get("params", {}).get("protocolVersion", "2025-06-18")
            reply(msg_id, {
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "spike92", "version": "0.0.0"},
            })
        elif method == "tools/list":
            reply(msg_id, {"tools": [TOOL]})
        elif method == "tools/call":
            args = msg.get("params", {}).get("arguments", {})
            outcome = delegate(args.get("deity", ""), args.get("harness", ""), args.get("handoff", ""))
            reply(msg_id, {
                "content": [{"type": "text", "text": json.dumps(outcome)}],
                "isError": "error" in outcome,
            })
        elif method == "ping":
            reply(msg_id, {})
        else:
            reply(msg_id, error={"code": -32601, "message": f"method not found: {method}"})


if __name__ == "__main__":
    if len(sys.argv) == 5 and sys.argv[1] == "--cli":
        print(json.dumps(delegate(sys.argv[2], sys.argv[3], sys.argv[4]), indent=2))
    else:
        serve()
