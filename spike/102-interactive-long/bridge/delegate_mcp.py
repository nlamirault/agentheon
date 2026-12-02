#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0
"""Spike #102 delegate() bridge: a stdio MCP server backed by Herdr Core (hc).

Extends the spike #92 prototype (spike/92-cross-harness/bridge/delegate_mcp.py)
with what issue #102 asks for:

* Two contracts, chosen with SPIKE102_MODE:
  - ``sync`` (default): ``delegate(deity, harness, handoff)`` blocks until the
    deity's result file holds a verdict, as in #92.
  - ``async``: ``delegate(...)`` returns a job id at once, and
    ``delegate_wait(job, timeout)`` blocks for at most ``timeout`` seconds and
    returns either ``running`` or the final outcome.
* A deadline that holds:
  - measured on CLOCK_MONOTONIC. On macOS, Python's time.monotonic() is
    mach_absolute_time() (CLOCK_UPTIME_RAW), which stops while the host
    sleeps; CLOCK_MONOTONIC keeps counting (clock_gettime(3));
  - checked at the top of every loop turn, before the verdict, so a verdict
    that lands while the bridge was stopped is reported as late, never as a
    silent success;
  - a timeout on every subprocess (each hc call);
  - an outer watchdog: a separate process (bridge/watchdog.py) that kills and
    removes the deity terminal once the deadline plus a grace period passes,
    even when this process is stopped or hung;
  - a heartbeat thread that records every gap in its 1 s tick and classifies
    it: both clocks jumped = this process was stalled (SIGSTOP, scheduler);
    only CLOCK_MONOTONIC jumped = the host slept.
* A stdin reader thread and one worker thread per tool call, so pings,
  ``notifications/cancelled`` and ``delegate_wait`` are served while a
  delegation runs. Every incoming message is logged with its clocks: that log
  answers whether the caller sends a cancel or a progress token.
* Progress notifications (``notifications/progress``) every
  SPIKE102_PROGRESS_EVERY seconds while a call runs, when the request carries
  ``_meta.progressToken``.

Run as an MCP server (stdio, newline-delimited JSON-RPC 2.0):
    python3 -I delegate_mcp.py
Run one delegation from a shell, same job code path:
    python3 -I delegate_mcp.py --cli <deity> <harness> <handoff-path>

Standard library only. Not production code: no auth, state kept in memory
(and mirrored to evidence/raw/jobs/ for inspection).
"""

import json
import os
import re
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

SPIKE = Path(__file__).resolve().parent.parent
ROOT = SPIKE.parent.parent
RAW = SPIKE / "evidence" / "raw"
JOBS = RAW / "jobs"
RESULTS = SPIKE / "results"
HANDOFFS = SPIKE / "handoffs"
LOG = RAW / "bridge.log"
WATCHDOG = Path(__file__).resolve().parent / "watchdog.py"

MODE = os.environ.get("SPIKE102_MODE", "sync")
TAG = os.environ.get("SPIKE102_TAG", "")
DEADLINE_S = float(os.environ.get("SPIKE102_DEADLINE", "900"))
GRACE_S = float(os.environ.get("SPIKE102_WATCHDOG_GRACE", "15"))
PROGRESS_EVERY_S = float(os.environ.get("SPIKE102_PROGRESS_EVERY", "30"))
CANCEL_KILLS = os.environ.get("SPIKE102_CANCEL_KILLS", "1") == "1"
CODEX_MODEL = os.environ.get("SPIKE102_CODEX_MODEL", "gpt-6-luna")
HC_WAIT_S = 10  # one bounded `hc wait`
HC_TIMEOUT_S = 30  # every other hc call
WAIT_CAP_S = 600  # longest delegate_wait accepted
GAP_S = 3.0  # a heartbeat gap above this is recorded as a pause

# Roster edges the spike Zeus may delegate to (the real bridge derives these
# from the caller's `handoffs` frontmatter).
CALLER_HANDOFFS = {"zeus": {"artemis"}}
PERSONAS = {
    ("artemis", "opencode"): SPIKE / ".opencode" / "agents" / "artemis.md",
    ("artemis", "codex-exec"): SPIKE / "personas" / "codex-artemis.md",
}
VERDICT_RE = re.compile(r"^# Verdict: (PASS|FAIL)\b")

_log_lock = threading.Lock()
_out_lock = threading.Lock()
_pauses = []  # every heartbeat gap above GAP_S, process-wide
_pause_lock = threading.Lock()
_jobs = {}
_inflight = {}  # JSON-RPC request id -> cancel event of the call
_inflight_lock = threading.Lock()


def mono():
    """Deadline clock: never goes back, keeps counting while the host sleeps."""
    return time.clock_gettime(time.CLOCK_MONOTONIC)


def uptime():
    """Stops while the host sleeps (macOS); same as mono() where unavailable."""
    clock = getattr(time, "CLOCK_UPTIME_RAW", time.CLOCK_MONOTONIC)
    return time.clock_gettime(clock)


def clocks():
    return {"wall": round(time.time(), 1), "mono": round(mono(), 1), "uptime": round(uptime(), 1)}


def log(event, **fields):
    RAW.mkdir(parents=True, exist_ok=True)
    line = json.dumps({**clocks(), "pid": os.getpid(), "tag": TAG, "mode": MODE, "event": event, **fields})
    with _log_lock, LOG.open("a", encoding="utf-8") as handle:
        handle.write(line + "\n")


def heartbeat(path):
    """Tick every second; record gaps; keep a file the watchdog can age."""
    last_m, last_u = mono(), uptime()
    while True:
        time.sleep(1)
        now_m, now_u = mono(), uptime()
        gap_m, gap_u = now_m - last_m, now_u - last_u
        if gap_m > GAP_S:
            kind = "host_sleep" if gap_u < gap_m / 2 else "process_stalled"
            pause = {"at_mono": round(last_m, 1), "mono_gap_s": round(gap_m, 1), "uptime_gap_s": round(gap_u, 1), "kind": kind}
            with _pause_lock:
                _pauses.append(pause)
            log("pause", **pause)
        try:
            path.write_text(json.dumps(clocks()), encoding="utf-8")
        except OSError:
            pass
        last_m, last_u = now_m, now_u


def hc(*args, timeout=HC_TIMEOUT_S):
    """Every hc call is bounded; a timeout is logged and returned, not raised."""
    try:
        proc = subprocess.run(["hc", *args], capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        log("hc_timeout", args=list(args), timeout=timeout)
        return subprocess.CompletedProcess(["hc", *args], 124, "", f"timeout after {timeout}s")
    log("hc", args=list(args), rc=proc.returncode, out=proc.stdout[-600:], err=proc.stderr[-600:])
    return proc


def terminal_info(name):
    proc = hc("get", name, "--json")
    try:
        data = json.loads(proc.stdout)
    except (json.JSONDecodeError, TypeError):
        return None, None
    return data.get("status"), data.get("state")


def launch_opencode(persona, prompt):
    # Headless and explicit persona, as in #92: the TUI has no --agent flag.
    return ["opencode", "run", "--standalone", "--agent", persona.stem, prompt]


def launch_codex_exec(persona, prompt):
    # Headless Codex: exits when the turn ends. No trust override, no bypass.
    return [
        "codex", "exec", "--ephemeral",
        "-m", CODEX_MODEL,
        "-c", 'model_reasoning_effort="low"',
        "-c", f"model_instructions_file={json.dumps(str(persona))}",
        "-s", "workspace-write",
        prompt,
    ]


# harness -> (argv builder, working directory of the deity)
LAUNCH = {"opencode": (launch_opencode, SPIKE), "codex-exec": (launch_codex_exec, ROOT)}


def parse_verdict(path):
    """Return PASS or FAIL when exactly one verdict line names one of them."""
    if not path.exists():
        return None
    hits = []
    for line in path.read_text(encoding="utf-8").splitlines():
        match = VERDICT_RE.match(line)
        if match and not ("PASS" in line and "FAIL" in line):
            hits.append(match.group(1))
    return hits[0] if len(hits) == 1 else None


class Job:
    def __init__(self, deity, harness, handoff_path):
        self.id = time.strftime("%Y%m%dT%H%M%S") + "-" + uuid.uuid4().hex[:6]
        self.deity, self.harness = deity, harness
        self.persona = PERSONAS[(deity, harness)]
        self.handoff = handoff_path
        self.result = RESULTS / f"{handoff_path.stem}.{harness}.{self.id}.result.md"
        # One terminal per job: a fixed per-deity name let a second launch
        # fail on `name_taken` and its cleanup kill the first job's deity.
        self.terminal = f"spike2-{harness}-{deity}"[:25] + "-" + self.id[-6:]
        self.address = None  # set from `hc run --json`; all cleanup uses it
        self.cancel = threading.Event()
        self.done = threading.Event()
        self.outcome = None
        self.started_m = mono()
        self.started_u = uptime()
        self.started_w = time.time()
        self.deadline_m = self.started_m + DEADLINE_S

    def save(self, state):
        JOBS.mkdir(parents=True, exist_ok=True)
        body = {"job": self.id, "state": state, "deity": self.deity, "harness": self.harness,
                "terminal": self.terminal, "result_file": str(self.result.relative_to(ROOT)),
                "deadline_s": DEADLINE_S, "outcome": self.outcome}
        (JOBS / f"{self.id}.json").write_text(json.dumps(body, indent=2), encoding="utf-8")


def validate(deity, harness, handoff, caller="zeus"):
    """Refuse anything outside the roster, the launch table or handoffs/."""
    if deity not in CALLER_HANDOFFS.get(caller, set()):
        return None, f"refused: {deity!r} is not in {caller}'s handoffs"
    if harness not in LAUNCH:
        return None, f"refused: harness {harness!r} is not in the launch table"
    if (deity, harness) not in PERSONAS:
        return None, f"refused: no persona for {deity} on {harness}"
    path = (ROOT / handoff).resolve()
    if HANDOFFS not in path.parents or not path.is_file():
        return None, f"refused: handoff must be an existing file under {HANDOFFS.relative_to(ROOT)}"
    return path, None


def run_job(job, progress=None):
    """Start the deity, wait for its verdict or the deadline, always clean up."""
    build, cwd = LAUNCH[job.harness]
    rel_handoff = job.handoff.relative_to(cwd)
    rel_result = job.result.relative_to(cwd)
    prompt = (
        f"Handoff file: {rel_handoff}. Write your verdict to {rel_result}. "
        "Follow your instructions exactly, then stop."
    )
    argv = build(job.persona, prompt)
    statuses, status, error, watchdog = [], "running", None, None
    marker = JOBS / f"{job.id}.watchdog.json"
    done_flag = JOBS / f"{job.id}.done"
    heartbeat_file = RAW / f"bridge-{os.getpid()}.heartbeat"
    JOBS.mkdir(parents=True, exist_ok=True)
    job.save("running")
    log("job_start", job=job.id, deity=job.deity, harness=job.harness, terminal=job.terminal,
        deadline_s=DEADLINE_S, grace_s=GRACE_S, argv=argv)
    launch = hc("run", "--bg", "--json", "--name", job.terminal, "--cwd", str(cwd), "--no-notify", "--", *argv)
    try:
        job.address = json.loads(launch.stdout).get("address") if launch.returncode == 0 else None
    except (json.JSONDecodeError, AttributeError):
        job.address = None
    if job.address is None:
        # Never clean up after a launch this job did not make: the name may
        # belong to another job's terminal.
        status, error = "launch_failed", f"hc run failed: {(launch.stderr or launch.stdout).strip()[:300]}"
    else:
        # Outer watchdog: its own process and session, so stopping this
        # process (kill -STOP <pid>) does not stop it.
        watchdog = subprocess.Popen(
            [sys.executable, "-I", str(WATCHDOG),
             "--terminal", job.address, "--seconds", str(DEADLINE_S + GRACE_S),
             "--heartbeat", str(heartbeat_file), "--marker", str(marker), "--done", str(done_flag),
             "--screen", str(RAW / f"screen-{job.terminal}-{job.id}-watchdog.txt")],
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        log("watchdog_start", job=job.id, watchdog_pid=watchdog.pid, fires_after_s=DEADLINE_S + GRACE_S)
    last_progress = mono()
    try:
        while status == "running":
            # 1. Deadline first: a verdict that arrived while this process was
            #    stopped must not turn into a silent success.
            now = mono()
            if now >= job.deadline_m:
                status = "deadline_exceeded"
                error = f"deadline of {DEADLINE_S:.0f}s passed {now - job.deadline_m:.1f}s ago"
                break
            if marker.exists():
                status = "deadline_exceeded"
                error = "outer watchdog fired before the bridge saw the deadline"
                break
            if job.cancel.is_set():
                status, error = "cancelled", "the caller cancelled the request"
                break
            if parse_verdict(job.result):
                status = "done"
                break
            # 2. Block on hc, bounded by the time left.
            left = job.deadline_m - mono()
            wait_s = max(1, min(HC_WAIT_S, int(left)))
            waited = mono()
            hc("wait", job.address, "--timeout", str(wait_s), "--json", timeout=wait_s + 20)
            agent_status, state = terminal_info(job.address)
            seen = {"status": agent_status, "state": state}
            if not statuses or statuses[-1] != seen:
                statuses.append(seen)
            if isinstance(agent_status, dict) and agent_status.get("state") == "blocked":
                status, error = "blocked", "terminal blocked (dialog or permission prompt); not answered"
                break
            if state == "finished" and not parse_verdict(job.result):
                status, error = "exited", "deity exited without a verdict line"
                break
            if progress and PROGRESS_EVERY_S > 0 and mono() - last_progress >= PROGRESS_EVERY_S:
                progress(round(mono() - job.started_m, 1), f"{job.deity} on {job.harness}: {state}")
                last_progress = mono()
            if mono() - waited < 2:
                # hc wait returned at once (idle, or a plain program): the
                # result file is the signal, so look again shortly.
                job.cancel.wait(3)
    finally:
        if job.address is not None:
            screen = hc("read", job.address, "--lines", "200")
            (RAW / f"screen-{job.terminal}.txt").write_text(screen.stdout, encoding="utf-8")
            hc("kill", job.address)
            hc("rm", job.address)
        done_flag.touch()
        if watchdog is not None:
            try:
                watchdog.wait(timeout=5)
            except subprocess.TimeoutExpired:
                watchdog.terminate()
    verdict = parse_verdict(job.result)
    with _pause_lock:
        pauses = [p for p in _pauses if p["at_mono"] >= job.started_m - 1]
    outcome = {
        "job": job.id,
        "deity": job.deity,
        "harness": job.harness,
        "status": status,
        "verdict": verdict if status == "done" else "NONE",
        "result_file": str(job.result.relative_to(ROOT)),
        "result_exists": job.result.exists(),
        "elapsed_s": round(mono() - job.started_m, 1),
        "elapsed_uptime_s": round(uptime() - job.started_u, 1),
        "elapsed_wall_s": round(time.time() - job.started_w, 1),
        "deadline_s": DEADLINE_S,
        "pauses": pauses,
        "watchdog_fired": marker.exists(),
        "hc_seen": statuses,
        "terminal": job.terminal,
        "address": job.address,
    }
    if status != "done":
        outcome["error"] = error
        if verdict:
            outcome["late_verdict"] = verdict
        if status == "deadline_exceeded":
            outcome["overrun_s"] = round(mono() - job.deadline_m, 1)
    elif mono() > job.deadline_m:
        # Verdict seen in time, but the report itself is late (for example the
        # process stopped right after the check): say so, never stay silent.
        outcome["reported_after_deadline_s"] = round(mono() - job.deadline_m, 1)
    if marker.exists():
        try:
            outcome["watchdog"] = json.loads(marker.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            outcome["watchdog"] = "unreadable"
    job.outcome = outcome
    job.save("finished")
    log("delegate_outcome", **outcome)
    job.done.set()
    return outcome


def start_job(deity, harness, handoff):
    path, error = validate(deity, harness, handoff)
    if error:
        return None, {"status": "refused", "error": error}
    job = Job(deity, harness, path)
    job.result.unlink(missing_ok=True)
    _jobs[job.id] = job
    return job, None


# ---------------------------------------------------------------- MCP server

TOOLS = [
    {
        "name": "delegate",
        "description": (
            "Start a deity in another harness through Herdr Core. In sync mode it waits "
            "and returns the verdict parsed from the deity's result file. In async mode it "
            "returns a job id at once: then call delegate_wait with that job."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "deity": {"type": "string", "description": "Roster slug, e.g. artemis"},
                "harness": {"type": "string", "description": "Target harness, e.g. opencode"},
                "handoff": {"type": "string", "description": "Handoff file path, relative to the repository root"},
            },
            "required": ["deity", "harness", "handoff"],
        },
    },
    {
        "name": "delegate_wait",
        "description": (
            "Wait at most `timeout` seconds for a job started by delegate. Returns "
            "status running (call again) or the final outcome with the verdict."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "job": {"type": "string", "description": "Job id returned by delegate"},
                "timeout": {"type": "number", "description": "Seconds to wait, 1 to 600; keep it at 60 or less"},
            },
            "required": ["job", "timeout"],
        },
    },
]


def write(body):
    with _out_lock:
        sys.stdout.write(json.dumps(body) + "\n")
        sys.stdout.flush()


def reply(msg_id, result=None, error=None):
    body = {"jsonrpc": "2.0", "id": msg_id}
    if error is not None:
        body["error"] = error
    else:
        body["result"] = result
    write(body)
    log("rpc_out", id=msg_id, is_error=bool(error) or bool((result or {}).get("isError")))


def tool_result(outcome):
    return {"content": [{"type": "text", "text": json.dumps(outcome)}],
            "isError": outcome.get("status") not in ("done", "running")}


def progress_sender(token):
    if token is None:
        return None

    def send(elapsed, message):
        write({"jsonrpc": "2.0", "method": "notifications/progress",
               "params": {"progressToken": token, "progress": elapsed, "message": message}})
        log("progress_out", token=str(token), progress=elapsed)
    return send


def call_tool(msg_id, name, args, token, cancel):
    progress = progress_sender(token)
    if name == "delegate":
        job, refusal = start_job(args.get("deity", ""), args.get("harness", ""), args.get("handoff", ""))
        if refusal:
            return tool_result(refusal)
        if MODE == "async":
            threading.Thread(target=run_job, args=(job,), daemon=True).start()
            return tool_result({"job": job.id, "status": "running", "terminal": job.terminal,
                                "deadline_s": DEADLINE_S,
                                "next": "call delegate_wait with this job and timeout 60 until status is not running"})
        job.cancel = cancel  # a cancelled sync call stops its own delegation
        return tool_result(run_job(job, progress))
    if name == "delegate_wait":
        job = _jobs.get(str(args.get("job", "")))
        if job is None:
            return tool_result({"status": "unknown_job", "error": f"no job {args.get('job')!r} in this bridge"})
        timeout = max(1.0, min(float(args.get("timeout", 60) or 60), WAIT_CAP_S))
        until = mono() + timeout
        last = mono()
        while not job.done.is_set() and mono() < until and not cancel.is_set():
            job.done.wait(min(1.0, max(0.0, until - mono())))
            if progress and PROGRESS_EVERY_S > 0 and mono() - last >= PROGRESS_EVERY_S:
                progress(round(mono() - job.started_m, 1), "waiting")
                last = mono()
        if job.done.is_set():
            return tool_result(job.outcome)
        return tool_result({"job": job.id, "status": "running",
                            "elapsed_s": round(mono() - job.started_m, 1), "deadline_s": DEADLINE_S})
    return {"content": [{"type": "text", "text": f"unknown tool {name}"}], "isError": True}


def worker(msg_id, name, args, token, cancel):
    try:
        result = call_tool(msg_id, name, args, token, cancel)
    except Exception as exc:  # noqa: BLE001 - a spike must answer, not die
        log("tool_exception", id=msg_id, error=repr(exc))
        result = {"content": [{"type": "text", "text": f"bridge error: {exc!r}"}], "isError": True}
    with _inflight_lock:
        _inflight.pop(msg_id, None)
    if cancel.is_set():
        # MCP: no response to a request the caller cancelled.
        log("response_suppressed", id=msg_id, reason="cancelled by caller")
        return
    reply(msg_id, result)


def serve():
    for raw in sys.stdin:
        raw = raw.strip()
        if not raw:
            continue
        msg = json.loads(raw)
        method, msg_id = msg.get("method"), msg.get("id")
        params = msg.get("params") or {}
        meta = params.get("_meta") or {}
        log("rpc_in", method=method, id=msg_id, has_progress_token="progressToken" in meta,
            params={k: v for k, v in params.items() if k not in ("arguments",)} if method != "initialize" else None,
            arguments=params.get("arguments") if method == "tools/call" else None)
        if method == "notifications/cancelled":
            target = params.get("requestId")
            with _inflight_lock:
                event = _inflight.get(target)
            if event is not None and CANCEL_KILLS:
                event.set()
            log("cancel_received", request_id=target, reason=params.get("reason"), matched=event is not None)
            continue
        if msg_id is None:
            continue  # other notifications (notifications/initialized, ...)
        if method == "initialize":
            version = params.get("protocolVersion", "2025-06-18")
            reply(msg_id, {
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "spike102", "version": "0.0.0"},
            })
        elif method == "tools/list":
            reply(msg_id, {"tools": TOOLS})
        elif method == "tools/call":
            cancel = threading.Event()
            with _inflight_lock:
                _inflight[msg_id] = cancel
            threading.Thread(
                target=worker,
                args=(msg_id, params.get("name"), params.get("arguments") or {}, meta.get("progressToken"), cancel),
                daemon=True,
            ).start()
        elif method == "ping":
            reply(msg_id, {})
        else:
            reply(msg_id, error={"code": -32601, "message": f"method not found: {method}"})
    log("stdin_closed")


def main():
    beat = RAW / f"bridge-{os.getpid()}.heartbeat"
    RAW.mkdir(parents=True, exist_ok=True)
    threading.Thread(target=heartbeat, args=(beat,), daemon=True).start()
    log("bridge_start", argv=sys.argv[1:], deadline_s=DEADLINE_S, grace_s=GRACE_S,
        progress_every_s=PROGRESS_EVERY_S, ppid=os.getppid(),
        clock_monotonic=str(time.get_clock_info("monotonic").implementation))
    if len(sys.argv) == 5 and sys.argv[1] == "--cli":
        job, refusal = start_job(sys.argv[2], sys.argv[3], sys.argv[4])
        print(json.dumps(refusal or run_job(job), indent=2))
    else:
        serve()


if __name__ == "__main__":
    main()
