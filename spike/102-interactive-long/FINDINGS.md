# Spike #102 — Interactive Zeus, Long Delegations, Codex Hop, Copilot Scoping: Findings

> Throwaway follow-up of spike #92 (PR #101) for issue #102 (epic #90). It
> feeds ADR 0007 (#91) and #93 to #97, and is not meant to be merged. Every
> claim below cites a command that was run, the CLI version that ran it, and
> an excerpt of its output. Raw captures stay in `evidence/raw/` (gitignored:
> they hold home paths, session ids and account details); the sanitized
> excerpts live in `evidence/*.txt`. Paths are relative to the repository root.

## Summary

| #   | Acceptance criterion (#102)                      | Result                                                                                       |
| --- | ------------------------------------------------ | -------------------------------------------------------------------------------------------- |
| 1   | Interactive Zeus (`claude --agent`, not `-p`)    | **PASS** (i1: verdict PASS from the result file, 19 s)                                       |
| 2   | Long delegation (at least 10 minutes)            | **PASS** (l1: 600 s task, verdict back after 617 s); caller behavior recorded below          |
| 3   | Sync versus async `delegate()`                   | **PASS**: async prototyped and compared; sync fails under a short caller timeout (l2, k3)    |
| 4   | Deadline that holds                              | **PASS** (d1: bridge stopped past its deadline reports `deadline_exceeded`, never PASS)      |
| 5   | Codex hop (`x1` as is, then `codex exec`)        | **PASS** (x1: PASS in 20 s, no trust dialog; x1e `codex exec`: PASS in 17 s)                 |
| 6   | Copilot: agent tool limited to named agents?     | **FAIL** (no per-caller scoping; built-in `explore` dispatched); tool `spike102root-delegate` |
| 7   | Tool name of a plugin-shipped MCP server         | Copilot **PASS** (`<server>-<tool>`); Claude and Codex **UNKNOWN** live (isolation, install) |
| 8   | Findings in the evidence style of #92            | **PASS** (this file)                                                                         |

Headlines:

- An interactive Claude Zeus holds a 10-minute delegation without blocking:
  after 120 s Claude moves the MCP call to a background task, keeps the
  request open, and resumes Zeus when the result arrives (l1).
- The synchronous `delegate` is not enough on its own: it fails when the
  caller's tool timeout is shorter than the task (Claude with
  `MCP_TOOL_TIMEOUT`, Codex by default at about 60 s). `delegate` plus
  `delegate_wait(job, timeout)` worked for both callers.
- #92's +459 s overrun was a 448 s host idle sleep (`pmset`). On macOS,
  Python's `time.monotonic()` stops during sleep; the bridge's deadline now
  uses `CLOCK_MONOTONIC`, an outer watchdog process, and a deadline check that
  comes before the verdict.
- Codex runs as a deity in both modes once the checkout is trusted, but as a
  caller it needs per-server tool approval and does not pass the Herdr scope
  to MCP servers.
- Copilot cannot scope its agent tool to named agents; its Zeus can reach the
  shell-capable built-in `explore` agent.

## Environment

All runs on 2026-12-02, macOS, on AC power, from the worktree of branch
`feat/102-spike-2-interactive-zeus`, inside the Herdr App (`HC_TERMINAL_ID`
set, `HERDR_ENV` unset). Versions (`evidence/versions.txt`):

```text
claude: 2.1.331 (Claude Code)
codex: codex-cli 0.173.0          (spike #92 ran 0.172.0)
opencode: opencode v2.4.1
hc: hc 0.1.22
herdr: herdr 0.9.5
python3: Python 3.15.2
copilot (--no-auto-update): GitHub Copilot CLI 1.0.117.
```

Copilot reports 1.0.117 because `--no-auto-update` "runs the version bundled
in the executable you launched rather than a newer previously downloaded one"
(`copilot --help`); spike #92's auto-update had downloaded 1.0.118, which runs
without the flag.

Cheapest model per harness, as in #92: Claude `haiku` (`claude-haiku-5-5`),
Codex `gpt-6-luna` with `model_reasoning_effort="low"`, OpenCode
`opencode/hy4-flash-free`, Copilot `auto`.

Every test agent ran in a Herdr Core terminal named `spike2-<case>` (Zeus) or
`spike2-<harness>-<deity>` (deity), at most two at a time, and was killed and
removed afterwards; each script prints `hc ls --all` filtered on `spike2` at
the end, and it was `[]` after every run. The exception is `x1`, which ran
#92's script as is and therefore named its terminals `spike92-*`.

Isolation, per invocation only: Claude `--setting-sources project`,
`--mcp-config` + `--strict-mcp-config`, `--allowedTools` for the delegate
tools; Copilot `--no-auto-update`, `COPILOT_AUTO_UPDATE=false`,
`COPILOT_PLUGIN_DIR_ONLY=true`, `--disable-builtin-mcps` and
`--disable-mcp-server` for each of the user's own servers (names read at run
time, never written down). Codex has no MCP server configured
(`codex mcp list`: "No MCP servers configured yet"). Long runs held a
process-scoped `caffeinate -i -w <script pid>` (see AC4: #92 lost 448 s to an
idle sleep).

## AC1 — Interactive Zeus

**Result: PASS.** Claude Code 2.1.331, hc 0.1.22, OpenCode v2.4.1.

Zeus is the plugin agent `agentheon-spike102:zeus` (`plugin/agents/zeus.md`,
`tools: Read, mcp__spike102__delegate, mcp__spike102__delegate_wait`). The
script starts it interactively, prompt in argv, and never types into it
(`scripts/zeus-interactive.sh i1`):

```sh
hc run --bg --json --name spike2-zeus-i1 --cwd <repo> --no-notify -- \
  env SPIKE102_TAG=i1 SPIKE102_MODE=sync SPIKE102_DEADLINE=300 \
  claude --agent agentheon-spike102:zeus --plugin-dir spike/102-interactive-long/plugin --model haiku \
    --setting-sources project --mcp-config spike/102-interactive-long/bridge/mcp.json --strict-mcp-config \
    --allowedTools "mcp__spike102__delegate mcp__spike102__delegate_wait" --session-id <uuid> \
    --max-budget-usd 1 -- "Handoff file: spike/102-interactive-long/handoffs/i1-opencode.md. Route it."
```

It is then observed with `hc wait spike2-zeus-i1 --timeout 15`, `hc get` and
`hc read`; the transcript of `--session-id` shows what Zeus saw; the verdict
is read from the result file named in the bridge's outcome. Excerpts
(`evidence/i1.txt`):

```text
hc status   15 s live {"app": "claude-code", "msg": "Reading spike/102-interactive-long/handoffs/i1-opencode.md", "state": "working"}
hc status   19 s live {"app": "claude-code", "state": "done"}
transcript   2.7s TOOL_USE mcp__spike102__delegate {"deity": "artemis", "harness": "opencode", "handoff": "spike/102-interactive-long/handoffs/i1-opencode.md"}
transcript  16.9s TOOL_RESULT (mcp__spike102__delegate) ok: {"job": "20261202T093542-f35be4", ..., "status": "done", "verdict": "PASS", ...}
transcript  17.7s TEXT ZEUS-RESULT: PASS spike/102-interactive-long/results/i1-opencode.opencode.20261202T093542-f35be4.result.md done
bridge       2.9s rpc_in tools/call id=2 progressToken=True
result file  # Verdict: PASS ✅
```

- No trust dialog and no permission prompt appeared: the delegate tools were
  pre-approved with `--allowedTools`, and reading the handoff needs no
  approval.
- `--max-budget-usd 1` was accepted without an error or a warning, but the
  flag "only works with --print" (`claude --help`), and the docs list no
  per-session spending or turn cap for interactive sessions
  (code.claude.com, *CLI reference*: "print mode only"). **An interactive
  Zeus has no per-invocation budget cap.**
- Zeus inherited the account's permission mode: the footer read
  `⏵⏵ auto mode on`, set by no flag of this spike. After its answer, Claude
  opened a dialog, `Teach auto mode about your environment? ❯ 1. Yes 2. Not
  now 3. Don't show again`; it was not answered (the terminal was killed). The
  long cases pass `--permission-mode manual` explicitly, as a launcher would
  (footer `⏸ manual mode on`, no dialog).
- hc reported Claude's state (`working` → `done`) even though user settings,
  where #92 found the herdr hook (`herdr integration status`: claude current),
  were not loaded. How Claude reports it was not investigated.
- Isolation is not complete: `--setting-sources project --strict-mcp-config`
  still loaded the user's `~/.claude/CLAUDE.md` as instructions, and the
  instructions block of one MCP server registered by a client mod, not by
  this spike (`mcp_instructions_delta: spike servers [], other servers 1` in
  the transcript). No tool of that server reached Zeus: the only MCP tools
  added were `mcp__spike102__delegate` and `mcp__spike102__delegate_wait`
  (`deferred_tools_delta`).
- Claude probes the server with `server/discover` before `initialize` (the
  bridge answers "method not found" and Claude goes on), and every
  `tools/call` carries `_meta.progressToken`.

## AC2 — Long delegation

**Result: PASS.** Claude Code 2.1.331, hc 0.1.22, OpenCode v2.4.1. The
delegated task is `bash fixtures/long-task.sh 600 <result>.slept`: it sleeps
600 s, then writes its own start and end times, so the wall time is proven by
the shell, not by the model. Artemis may run only that command (OpenCode rule
`{action: shell, resource: "bash fixtures/long-task.sh *", effect: allow}`).

### What Claude Code (interactive) does with a call held open

Documented defaults (code.claude.com, *Environment variables* and *MCP*):

| Setting                              | Default                                  | Doc quote                                                                                                              |
| ------------------------------------ | ---------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `MCP_TOOL_TIMEOUT`                   | 100000000 ms (about 28 h)                | "Timeout in milliseconds for MCP tool execution (default: 100000000, about 28 hours)"                                  |
| `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT`  | 1800000 ms for stdio servers             | "sends no response and no progress notification for this long, the tool call aborts with an error"                     |
| `CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS` | two minutes, main conversation only      | "An MCP tool call in the main conversation that is still running after two minutes moves to a background task"        |
| per-server `timeout` (`.mcp.json`)   | none                                     | "a hard wall-clock limit per tool call, and progress notifications from the server don't extend it"                    |

Runs (`scripts/zeus-interactive.sh <case>`, interactive Zeus as in AC1 plus
`--permission-mode manual`, sync `delegate`, handoff `l1-long-opencode.md`):

| Case | Caller setting                          | What happened                                                                                                                  |
| ---- | --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| l1   | defaults                                | Backgrounded at 120 s, Zeus ended its turn; the call settled at 617 s, Zeus resumed unprompted: **PASS**                        |
| l2   | `MCP_TOOL_TIMEOUT=300000`               | Backgrounded at 120 s; at 302 s Claude timed the call out and sent `notifications/cancelled`; Zeus answered NONE               |
| l3   | `CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS=0`  | Session blocked on the call (spinner, `esc to interrupt`); `hc interrupt` at 182 s stopped it and sent `notifications/cancelled` |

l1, what Zeus saw (`evidence/l1.txt`, transcript of its session):

```text
   2.3s TOOL_USE mcp__spike102__delegate {"deity": "artemis", "harness": "opencode", "handoff": "spike/102-interactive-long/handoffs/l1-long-opencode.md"}
 122.4s TOOL_RESULT (mcp__spike102__delegate) ok: MCP tool "spike102/delegate" is still running after 120s. It was moved to the background
        as task kjlno31dp and keeps running; you'll receive a notification with the result when it completes. You can keep working in the meantime. ...
 123.4s TEXT The delegation to Artemis (opencode) ... was moved to the background as task `kjlno31dp`, so I have no verdict yet. I'm ending my turn here. ...
 617.7s USER <task-notification> <task-id>kjlno31dp</task-id> <status>completed</status> <summary>MCP task kjlno31dp (spike102/delegate) completed.</summary>
        <result> {"job": "20261202T093918-f1e288", ..., "status": "done", "verdict": ...
 618.8s TEXT ZEUS-RESULT: PASS spike/102-interactive-long/results/l1-long-opencode.opencode.20261202T093918-f1e288.result.md done
```

l1, the bridge and the deity:

```text
bridge    2.4s rpc_in tools/call id=2 progressToken=True
bridge  617.6s delegate_outcome {"status": "done", "verdict": "PASS", "elapsed_s": 615.2, "elapsed_uptime_s": 615.2, "elapsed_wall_s": 615.2}
bridge  617.6s rpc_out id=2 is_error=False
bridge  progress notifications sent: 20 (at elapsed 30.2 s ... 602.9 s)
marker  started=2026-12-02T08:39:25Z finished=2026-12-02T08:49:25Z seconds=600
result  # Verdict: PASS ✅ ... - long task: LONG-TASK-DONE 600s
hc      137 s live {"app": "claude-code", "msg": "1 MCP task still running", "state": "working"}
hc      620 s live {"app": "claude-code", "state": "done"}
screen  ✻ Sautéed for 2m 3s · done 9:41 AM · 1 MCP task still running ... ⏸ manual mode on · 1 MCP task · ↓ to manage
screen  ⏺ MCP task kjlno31dp (spike102/delegate) completed.
        ⏺ ZEUS-RESULT: PASS spike/102-interactive-long/results/l1-long-opencode.opencode.20261202T093918-f1e288.result.md done
```

l2 and l3 (`evidence/l2.txt`, `evidence/l3.txt`):

```text
l2  302.1s USER <task-notification> ... <status>failed</status> ... Task failed: MCP server "spike102" tool "delegate" timed out after 300s
l2  303.4s TEXT ZEUS-RESULT: NONE - failed (MCP `spike102/delegate` timed out after 300s; no result file path was returned)
l2  bridge 302.1s cancel_received {"request_id": 2, "reason": "SdkError: Request timed out", "matched": true}
l2  bridge 304.2s delegate_outcome {"status": "cancelled", "verdict": "NONE", "elapsed_s": 302.1, "error": "the caller cancelled the request"}
l2  bridge progress notifications sent: 10 (at elapsed 30.2 s ... 301.7 s)
l3  screen ⏺ Reading 1 file, calling spike102 · 2m 59s… ⎿  artemis on opencode: live ... ⏸ manual mode on · esc to interrupt
l3  hc interrupt: {"key":"esc","outcome":"stopped"}
l3  182.1s TOOL_RESULT (mcp__spike102__delegate) ERROR: The user doesn't want to proceed with this tool use. ...
l3  bridge 182.2s cancel_received {"request_id": 2, "reason": "AbortError: user-cancel", "matched": true}
l3  screen ⎿  Interrupted · What should Claude do instead?
```

What this means:

- **The MCP request stays open while the call runs in the background**: the
  bridge answered the same request (`id=2`) at 617.6 s. The background task is
  Claude's, not the server's: the docs say it "doesn't survive exiting the
  session".
- **The user can interrupt.** Backgrounded (l1, l2), the session is free: the
  user can type, and `/tasks` can stop the task (docs). Blocking (l3), `Esc`
  stops the call. In both the timeout (l2) and the interrupt (l3) cases,
  Claude sends `notifications/cancelled` with the request id and a reason
  (`SdkError: Request timed out`, `AbortError: user-cancel`). The docs do not
  say this for ordinary calls; this log does.
- **The deity is not orphaned only because this bridge listens for the
  cancel.** It reads stdin on its own thread and kills the deity's terminal;
  #92's single-threaded bridge would not have read the cancel until its own
  deadline.
- Progress notifications did not extend `MCP_TOOL_TIMEOUT` (l2 timed out at
  302 s after ten of them), as documented. Claude shows the progress message
  under the running call (l3: `⎿  artemis on opencode: live`).
- hc keeps the interactive Zeus `working` while a background MCP task runs
  (`1 MCP task still running`), so `hc wait` on Zeus covers the whole
  delegation, not only Zeus's turn.

### Idle timeout and progress notifications (headless, `claude -p`)

`scripts/zeus-print.sh p0|p1`: the same Zeus with `claude -p` (no
auto-background in print mode) on a 200 s task, with the idle window lowered
to 60 s (`CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=60000`). p0 sends no progress
(`SPIKE102_PROGRESS_EVERY=0`), p1 sends one every 20 s (`evidence/p0.txt`,
`evidence/p1.txt`):

```text
p0  TOOL_RESULT [main] (mcp__spike102__delegate) ERROR: MCP server "spike102" tool "delegate" sent no response or progress for 60s; aborting.
    If this server is configured in your MCP settings, set a per-server "timeout" (ms) to allow longer silent runs for just this server; ...
p0  RESULT text: ZEUS-RESULT: NONE (no result file, delegate call timed out) ...     (duration_ms: 63692)
p0  bridge: no notifications/cancelled received; the bridge ended with the claude -p process
p1  bridge 217.4s delegate_outcome {"status": "done", "verdict": "PASS", "elapsed_s": 215.8}   progress notifications sent: 10
p1  RESULT text: ZEUS-RESULT: PASS spike/102-interactive-long/results/s1-short-sleep-opencode.opencode.20261202T101831-a96c67.result.md done
```

- Progress notifications reset Claude's idle timeout (p1) but not its
  wall-clock timeout (l2). With the stdio default of 30 minutes, a silent
  bridge would abort any delegation longer than 30 minutes; the bridge must
  send progress.
- Unlike the wall-clock timeout (l2) and `Esc` (l3), the idle abort sent **no
  cancel**: in an interactive session the deity would run on until the
  bridge's own deadline.

### Other calling harnesses

**Codex 0.173.0 (`codex exec`) as the caller** (`scripts/codex-caller.sh
k0..k4`; the server is passed with `-c mcp_servers.spike102.*`, nothing is
written to the Codex config; `evidence/k*.txt`):

```text
k0 item.completed {"type": "mcp_tool_call", "server": "spike102", "tool": "delegate_wait", "status": "failed", ...
                   "error": {"message": "MCP tool call requires approval, but approval policy is never"}}
k2 (+ -c mcp_servers.spike102.default_tools_approval_mode="approve")
   item.completed {"type": "mcp_tool_call", "server": "spike102", "tool": "delegate_wait", ... "result": "... unknown_job ..."}
   agent_message: Tool: `mcp__spike102__delegate_wait` ...
k3 (sync delegate, 200 s task)
   item.started {"type": "mcp_tool_call", "server": "spike102", "tool": "delegate", "status": "in_progress", ...}
   agent_message: Tool called: `mcp__spike102__delegate` | Result: **not returned**. The call is still running; I did not retry.
   turn.completed (wall 68 s); the MCP call never completed; bridge log: tools/call at 12.5 s, no notifications/cancelled
k4 (async: delegate, then delegate_wait(job, 40) six times)
   agent_message: ... Final result: **done — PASS**. Result file: spike/102-interactive-long/results/s1-short-sleep-opencode.opencode.20261202T102652-77b9f3.result.md
```

- `codex exec` refuses an MCP tool call that needs approval. The per-server
  key `default_tools_approval_mode` (listed by `codex mcp add`; values `auto`,
  `prompt`, `writes`, `approve` from the binary's strings, not in the docs
  read) set to `approve` for this server only lets the call through (k2). It
  is the equivalent of Claude's `--allowedTools`, not a trust override.
- **A synchronous call longer than about a minute does not survive in
  `codex exec`** (k3): the model was told the call was still running, the
  turn ended, and Codex exited with the call open. No `item.completed` and no
  `notifications/cancelled` came; the bridge's last log line (it logs every
  10 s) is 50.4 s after the call, so the server was stopped within about
  60 s. That matches the documented default `tool_timeout_sec` of 60 s
  (Codex docs, *MCP → Other configuration options*, read from a summarized
  page, so not quoted here). The async contract completed the same 200 s task
  (k4).
- **Codex does not pass the caller's `HC_*` variables to MCP servers.** In k3
  the bridge's `hc run` reached the default Herdr Core scope, not this
  session's: the deity was invisible to `hc ls` here, outlived the run, and
  was found and removed by the next run's cleanup (`evidence/k4-attempt1.txt`:
  `name_taken`). k4 passed `HC_SOCKET`, `HC_SCOPE` and `HC_SESSION` in the
  server's `env` table. The binary also knows an `env_vars` key for MCP stdio
  servers (format not verified).

**GitHub Copilot CLI 1.0.117 as the caller** (`scripts/copilot-probe.sh
c2|c3`, `evidence/copilot-c3.txt`): a short delegation (c2, AC7) and a 200 s
one (c3) both passed through the plugin-shipped server, synchronously:

```text
c3 tool.execution_start {"toolName": "spike102root-delegate", "arguments": {"deity": "artemis", "handoff": "spike/102-interactive-long/handoffs/s1-short-sleep-opencode.md", ...}}
c3 bridge  15.1s rpc_in tools/call id=5 progressToken=True
c3 bridge 231.9s delegate_outcome {"status": "done", "verdict": "PASS", "elapsed_s": 216.8}   progress notifications sent: 7
c3 tool.execution_complete {... "success": true, "result": {"content": "{\"job\":\"20261202T104154-3fa97f\", ... \"verdict\":\"PASS\" ...
c3 --- answer: ZEUS-RESULT: PASS spike/102-interactive-long/results/s1-short-sleep-opencode.opencode.20261202T104154-3fa97f.result.md done
```

Copilot sends a `_meta.progressToken` with `tools/list` and `tools/call`. It
held a 217 s call (with progress every 30 s); its upper limit is **UNKNOWN**:
`copilot help mcp` documents no tool-call timeout, and the docs read give
none.

## AC3 — Sync versus async `delegate()`

**Result: the synchronous call fails as soon as the caller's tool timeout is
shorter than the task (Claude l2, Codex k3); the async prototype completes
under the same limits (Claude l4, Codex k4: PASS).** Claude Code 2.1.331,
Codex 0.173.0, same bridge in `SPIKE102_MODE=async`.

In async mode `delegate` returns `{"job": ..., "status": "running"}` at once,
and `delegate_wait(job, timeout)` blocks at most `timeout` seconds (Zeus was
told to pass 60) and returns `running` or the final outcome. l4 ran the same
600 s handoff as l2, with the same `MCP_TOOL_TIMEOUT=300000`
(`scripts/zeus-interactive.sh l4`, `evidence/l4.txt`):

```text
   2.0s TOOL_USE mcp__spike102__delegate {"deity": "artemis", "harness": "opencode", "handoff": "spike/102-interactive-long/handoffs/l1-long-opencode.md"}
   2.1s TOOL_RESULT (mcp__spike102__delegate) ok: {"job": "20261202T100703-592205", "status": "running", "terminal": "spike2-opencode-artemis", ...}
   2.8s TOOL_USE mcp__spike102__delegate_wait {"job": "20261202T100703-592205", "timeout": 60}
  62.8s TOOL_RESULT (mcp__spike102__delegate_wait) ok: {"job": "20261202T100703-592205", "status": "running", "elapsed_s": 60.7, ...}
  ...   (ten waits of 60 s each)
 610.6s TOOL_USE mcp__spike102__delegate_wait {"job": "20261202T100703-592205", "timeout": 60}
 618.3s TOOL_RESULT (mcp__spike102__delegate_wait) ok: {"job": "20261202T100703-592205", ..., "status": "done", "verdict": "PASS", ...}
 618.9s TEXT ZEUS-RESULT: PASS spike/102-interactive-long/results/l1-long-opencode.opencode.20261202T100703-592205.result.md done
marker  started=2026-12-02T09:07:10Z finished=2026-12-02T09:17:10Z seconds=600
bridge  618.3s delegate_outcome {"status": "done", "verdict": "PASS", "elapsed_s": 616.2}
```

| Property                          | Sync `delegate` (l1, l2, l3)                                                         | Async `delegate` + `delegate_wait` (l4)                                                 |
| --------------------------------- | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------- |
| Model turns for a 10 min task     | 1 tool call, plus 1 turn when the task notification arrives                         | 12 tool calls (one per minute); each adds a round trip to the context                    |
| Caller tool timeout below the task | **fails** (l2: cancelled at 302 s; k3: Codex gave up at about 60 s)                  | **works**: every call is bounded by its `timeout` (l4, k4)                               |
| Claude interactive session        | free after 120 s (auto-background), result delivered as a task notification          | Zeus's turn stays busy for the whole task; nothing wakes Zeus if it ends its turn        |
| Callers without auto-background   | blocked for the whole task (l3, `claude -p` p1) or failed (Codex k3)                 | never blocked longer than one `timeout`                                                  |
| Cancellation                      | caller cancels the request; the bridge kills the deity (l2, l3)                      | cancelling a wait leaves the job running; a separate cancel tool would be needed          |
| Where the state lives             | the open request; Claude's background task dies with the session                     | the bridge process (in memory, mirrored to `evidence/raw/jobs/`); it dies with Zeus      |

Recommendation for #96: offer both on the same server. Keep `delegate`
synchronous for callers that background long calls themselves (Claude
interactive) and send progress notifications while it runs; add
`delegate_start` / `delegate_wait(job, timeout ≤ 60)` for callers with short
tool timeouts or none of that machinery, with a wait shorter than the
smallest caller timeout. Make jobs durable (a job file per delegation,
re-attachable by id) and add `delegate_cancel(job)`. The issue's own shape,
`delegate` returning a job id, would break the synchronous path for Claude.

## AC4 — Deadline that holds

**Result: PASS.** Python 3.15.2 (macOS), hc 0.1.22, OpenCode v2.4.1.

### Why #92's deadline overran: host idle sleep (now proven)

#92's bridge saw no `hc` call between +10 s and +459 s of the delegation that
started at 07:50:04 (`spike/92-cross-harness/evidence/bridge-outcomes.jsonl`:
ended at wall 1796194663.2 = 07:57:43 after 459.2 s). The host's power log
for that window (`pmset -g log`, `evidence/pmset-spike92-window.txt`):

```text
2026-12-02 07:50:11 +0100 Sleep Idle Sleep
2026-12-02 07:57:39 +0100 DarkWake DarkWake from Deep Idle
```

The host slept 448 s, from 07:50:11 to 07:57:39: the whole gap. The bridge
and its deity were frozen with it.

### The clock matters on macOS

```text
time.monotonic(): namespace(implementation='mach_absolute_time()', monotonic=True, adjustable=False, ...)
CLOCK_MONOTONIC   clock that increments monotonically, ... and will continue to increment while the system is asleep.
CLOCK_UPTIME_RAW  clock that increments monotonically, ... but that does not increment while the system is asleep.
                  The returned value is identical to the result of mach_absolute_time() ...
```

(`python3 -c 'import time; print(time.get_clock_info("monotonic"))'` and
`man clock_gettime`, `evidence/versions.txt`.) Python's `time.monotonic()` is
`CLOCK_UPTIME_RAW` on macOS: **a deadline on `time.monotonic()` would not have
counted #92's 448 s at all.** #92 used `time.time()`, which counts sleep but
can be set. The new bridge measures the deadline on
`time.clock_gettime(time.CLOCK_MONOTONIC)` and also reads `CLOCK_UPTIME_RAW`,
so a gap can be classified: both clocks jumped = this process was stalled;
only `CLOCK_MONOTONIC` jumped = the host slept.

### Design (`bridge/delegate_mcp.py`, `bridge/watchdog.py`)

- Every loop turn checks the deadline **before** the verdict, so a verdict
  written while the bridge was stopped is reported as `late_verdict`, never
  as success. A verdict seen in time but reported late carries
  `reported_after_deadline_s`.
- Every `hc` call is a `subprocess.run(..., timeout=...)`; a timeout is
  logged and the loop goes on.
- An outer watchdog runs in its own process and session
  (`start_new_session=True`): at deadline plus a grace period it saves the
  deity's screen, runs `hc kill` and `hc rm`, and writes a marker that the
  bridge reads when it runs again.
- A heartbeat thread ticks every second, records every gap over 3 s with
  both clocks, and keeps a file whose age the watchdog reports.

### Proof: pausing only the bridge (`kill -STOP` / `kill -CONT` on its PID)

Command: `scripts/deadline-stop.sh <case>` runs one delegation with the bridge
in `--cli` mode (the same job code as the MCP server), OpenCode Artemis on the
short gate:

```sh
env SPIKE102_TAG=d1 SPIKE102_DEADLINE=60 SPIKE102_WATCHDOG_GRACE=10 \
  python3 -I spike/102-interactive-long/bridge/delegate_mcp.py --cli artemis opencode \
  spike/102-interactive-long/handoffs/i1-opencode.md &
pid=$!; sleep 5; kill -STOP "$pid"; sleep 120; kill -CONT "$pid"; wait "$pid"
```

| Case | Deadline | Pause (STOP at 5 s) | Outcome                                                                                       |
| ---- | -------- | ------------------- | --------------------------------------------------------------------------------------------- |
| d0   | 120 s    | none                | `done`, PASS, 13.2 s                                                                          |
| d1   | 60 s     | 120 s               | `deadline_exceeded`, verdict NONE, `late_verdict` PASS, overrun 65.1 s, watchdog fired at 70 s |
| d2   | 120 s    | 30 s                | `done`, PASS, 35.2 s, the 31 s stall recorded                                                 |

Excerpts from the rerun on the fixed bridge (one terminal per job, see #96;
`evidence/d1.txt`, `evidence/d2.txt`; the first runs gave the same outcomes):

```text
d1 t=5 kill -STOP; state=TN
d1 t=125 before kill -CONT; state=TN; spike2 terminals: []
d1 watchdog markers written during this run: jobs/20261202T103854-0b2919.watchdog.json
d1 {"status": "deadline_exceeded", "verdict": "NONE", "late_verdict": "PASS", "elapsed_s": 125.1, "deadline_s": 60.0,
    "overrun_s": 65.1, "watchdog_fired": true,
    "pauses": [{"mono_gap_s": 121.1, "uptime_gap_s": 121.1, "kind": "process_stalled"}], "error": "deadline of 60s passed 65.1s ago"}
d1 watchdog: {"event": "watchdog_fired", "after_s": 70.3, "bridge_heartbeat_age_s": 66.3, "hc_rc": {"read": 0, "kill": 0, "rm": 0}}
d1 125.1s hc_timeout {"args": ["wait", "t1ht", "--timeout", "10", "--json"], "timeout": 30}
d2 t=35 before kill -CONT; state=TN; spike2 terminals: ['spike2-opencode-artemis-6b7881']
d2 {"status": "done", "verdict": "PASS", "elapsed_s": 35.2, "pauses": [{"mono_gap_s": 31.1, "uptime_gap_s": 31.1, "kind": "process_stalled"}]}
```

- In d1 the deity wrote its PASS verdict while the bridge was stopped. The
  watchdog, still running, killed and removed the deity's terminal at 70 s
  (no `spike2-*` terminal was left before `kill -CONT`). On resume the bridge
  reported the overrun, the late verdict and the stall; it did not hang and
  did not succeed.
- The `hc wait` that was running when the bridge stopped hit its subprocess
  timeout during the pause; it was logged and did not raise.
- Not tested live: a real host sleep during a run (it cannot be forced without
  changing the host's power state). The `host_sleep` classification is
  therefore **UNKNOWN** in practice; its basis is the man page above.

## AC5 — Codex hop

**Result: PASS for both.** Codex 0.173.0, Claude Code 2.1.331, hc 0.1.22.

### `spike/92-cross-harness/scripts/cross-harness.sh x1`, run as is

Same command as #92 (`claude -p` Zeus → `mcp__spike92__delegate` → Codex TUI
Artemis in `hc`, `codex --no-daemon -m gpt-6-luna -c 'model_reasoning_effort="low"'
-c model_instructions_file=... -s workspace-write -a never "<prompt>"`).
Excerpts (`evidence/x1-spike92.txt`):

```text
case=x1 wall_seconds=21
TOOL_USE [main] mcp__spike92__delegate {"deity": "artemis", "harness": "codex", "handoff": "spike/92-cross-harness/handoffs/x1-codex.md"}
TOOL_RESULT [main] (mcp__spike92__delegate) ok: {"deity": "artemis", "harness": "codex", "verdict": "PASS", ...}
RESULT text: ZEUS-RESULT: PASS spike/92-cross-harness/results/x1-codex.codex.20261202T095344.result.md
#92 bridge: "verdict": "PASS", "elapsed_s": 17.3, "hc_statuses_seen": [{"app": "codex", "state": "idle"}, {"app": "codex", "state": "done"}]
Codex screen:  >_ OpenAI Codex (v0.173.0) ... • Ran cat > spike/92-cross-harness/results/x1-codex... • ARTEMIS-RESULT: PASS ...
```

- No folder-trust dialog: the user had trusted the main checkout, and #92's
  dialog said trust "will apply to the repository root", which covers this
  worktree.
- Codex 0.173.0 now reports its state to hc (`idle` → `done`) with no herdr
  integration installed; with 0.172.0 #92 saw `"status": null`. The TUI hop
  can use `hc wait` like OpenCode's.
- The run wrote `spike/92-cross-harness/results/x1-codex.codex.20261202T095344.result.md`
  and raw captures under `spike/92-cross-harness/evidence/raw/`. They were
  moved here (`results/x1-codex.codex.20261202T095344.spike92-script.result.md`,
  `evidence/x1-spike92.txt`) so that spike #92's folder is unchanged
  (`git status` lists only `spike/102-interactive-long/`).

### Headless equivalent: `codex exec`

The bridge's `codex-exec` launcher (`scripts/zeus-print.sh x1e`, same Zeus
flags as `x1`):

```sh
codex exec --ephemeral -m gpt-6-luna -c 'model_reasoning_effort="low"' \
  -c model_instructions_file="<spike>/personas/codex-artemis.md" -s workspace-write \
  "Handoff file: spike/102-interactive-long/handoffs/x1e-codex-exec.md. Write your verdict to ..."
```

```text
TOOL_USE [main] mcp__spike102__delegate {"deity": "artemis", "harness": "codex-exec", ...}
bridge  16.8s delegate_outcome {"status": "done", "verdict": "PASS", "elapsed_s": 15.2}
bridge  hc seen: [{"status": null, "state": "live"}, {"status": null, "state": "finished"}]
RESULT text: ZEUS-RESULT: PASS spike/102-interactive-long/results/x1e-codex-exec.codex-exec.20261202T095430-05437b.result.md done
```

- `codex exec` is a plain program for hc (`status: null`); its exit plus the
  result file are the completion signal, as for `opencode run`.
- No trust flag was passed (`codex exec --trust` "Save[s] trust for this
  project and future chats", `codex exec --help`; never used), and no prompt
  appeared. How `codex exec` behaves in an **untrusted** checkout was not
  tested (**UNKNOWN**); the docs read do not say.

## AC6 — Copilot scoping

**Result: FAIL — Copilot's native agent tool cannot be limited to named
custom agents; the only lever is global. The delegate MCP tool appears as
`<server>-<tool>`.** GitHub Copilot CLI 1.0.117 (`--no-auto-update`).

Docs (docs.github.com, *Custom agents configuration → Tools → Tool
aliases*): "`agent` | `custom-agent`, `Task` | "Custom agent" tools | Allows a
different custom agent to be invoked to accomplish a task." No property or
syntax restricts the target ("All unrecognized tool names are ignored"), and
the permission rule kinds are `shell`, `write`, `read`, `memory`,
`<mcp-server-name>(tool)` and `url` (`copilot help permissions`): there is no
`agent(...)` rule.

Live probe (`scripts/copilot-probe.sh c1`): `zeus-copilot` declared
`tools: ["read", "agent", "spike102/delegate"]` (renamed to
`spike102root/delegate` afterwards, see AC7) and is asked to call the agent
tool three times (`evidence/copilot-c1.txt`):

```sh
env COPILOT_AUTO_UPDATE=false COPILOT_PLUGIN_DIR_ONLY=true SPIKE102_TAG=c1 SPIKE102_DEADLINE=300 \
  copilot --no-auto-update --plugin-dir spike/102-interactive-long/plugin-mcp \
    --agent agentheon-spike102-mcp:zeus-copilot --model auto --max-ai-credits 30 --disable-builtin-mcps \
    --disable-mcp-server <user-server> ... --no-custom-instructions --no-ask-user --output-format json -p "<probe>"
```

```text
subagent.selected {"agentDisplayName": "zeus-copilot", "tools": ["read", "agent", "spike102/delegate"], ...}
tool.execution_start {"toolName": "task", "arguments": {"prompt": "Reply HERA-OK", "agent_type": "agentheon-spike102-mcp:hera", "mode": "sync", ...}}
tool.execution_complete {... "success": true, "result": {"content": "HERA-OK ..."}}
tool.execution_complete {... "success": false, "error": {"message": "Unknown agent_type: agentheon-spike102-mcp:artemis. Valid types are: explore, task,
    general-purpose, rubber-duck, code-review, research, security-review, agentheon-spike102-mcp:hera, agentheon-spike102-mcp:zeus-copilot, agentheon-spike102-mcp:zeus"}}
tool.execution_start {"toolName": "task", "arguments": {"prompt": "Reply EXPLORE-OK. Use no tool.", "agent_type": "explore", "mode": "sync", ...}}
subagent.started {"agentName": "explore", ...}
subagent.selected {"tools": ["grep", "glob", "view", "bash", "read_bash", "stop_bash", ...]}
subagent.failed {"agentName": "explore", "error": "400 The requested model is not supported."}
--- answer: 1. Tools available: `functions.view`, `functions.task`, `functions.skill`, `functions.sql`, `functions.read_agent`, `functions.list_agents`, ...
```

- The `agent` alias becomes the `task` tool (plus `read_agent`,
  `list_agents`, `write_agent`), selected by `agent_type`. Its valid types are
  every built-in agent and every model-invocable custom agent.
- **The built-in `explore` agent, which has `bash`, was dispatched** from a
  Zeus whose own tools were read, agent and delegate (`subagent.started`); it
  failed only because the model was not available to it. A Copilot Zeus can
  therefore reach a shell through `agent`, as #92 found for Claude with a bare
  `Agent`.
- `disable-model-invocation: true` on Artemis removed it from the valid
  types: that hides a deity from **every** caller, so it cannot express
  "Zeus may call Hera but not Artemis".
- `skill` and `sql` stay available, as in #92.
- c2's first attempt (`evidence/copilot-c2-attempt1.txt`) shows a further
  risk: with no working delegate tool, Copilot Zeus routed the handoff through
  `task` to the Claude-format `zeus` agent (its `model: haiku` is not
  available in Copilot) and then answered `ZEUS-RESULT: FAIL` from a routing
  error: a verdict no deity produced.

The delegate tool name: see AC7 (`spike102root-delegate`).

## AC7 — Tool name of a plugin-shipped MCP server

**Result: PASS for Copilot (`spike102root-delegate`); Claude UNKNOWN live
(documented `mcp__plugin_<plugin>_<server>__<tool>`); Codex UNKNOWN (a
plugin needs an install; a per-invocation server is `mcp__spike102__<tool>`).**

`plugin-mcp/.mcp.json` declares the same bridge twice: `spike102` with a path
relative to the repository root, and `spike102root` with
`${CLAUDE_PLUGIN_ROOT}/../bridge/delegate_mcp.py`. `claude plugin validate`
accepts it and lists both servers (`evidence/plugin-validate.txt`).

| Harness                 | How the server was loaded                          | Name the model sees                                     | Name in an agent's `tools` / allow rule                              |
| ----------------------- | -------------------------------------------------- | ------------------------------------------------------- | -------------------------------------------------------------------- |
| Claude Code 2.1.331     | `--mcp-config` (`bridge/mcp.json`)                 | `mcp__spike102__delegate` (i1, l1)                      | `mcp__spike102__delegate`                                            |
| Claude Code 2.1.331     | plugin `.mcp.json`                                 | **UNKNOWN live**; documented `mcp__plugin_agentheon-spike102-mcp_spike102__delegate` | same                                                   |
| Copilot CLI 1.0.117     | plugin `.mcp.json` (`configSource: plugin`)        | `spike102root-delegate` (c2)                            | `spike102root/delegate` in `tools`; `spike102root(delegate)` to allow |
| Codex 0.173.0           | `-c mcp_servers.spike102.*`                        | `mcp__spike102__delegate`, `mcp__spike102__delegate_wait` (k2, k3, k4); event fields `server`, `tool` | `default_tools_approval_mode` per server     |

Copilot (`scripts/copilot-probe.sh c2`, `evidence/copilot-c2.txt`):

```text
session.mcp_server_status_changed {"serverName": "spike102", "status": "failed", "error": "MCP server process exited before completing the MCP
    initialize handshake (exit code 2); last stderr: ... can't open file 'spike/102-interactive-long/plugin-mcp/spike/102-interactive-long/bridge/delegate_mcp.py' ..."}
session.mcp_server_status_changed {"serverName": "spike102root", "status": "connected", "configSource": "plugin"}
tool.execution_start {"toolName": "spike102root-delegate", "arguments": {"deity": "artemis", ...}, "mcpServerName": "spike102root",
    "mcpConfigSource": "plugin", "mcpToolName": "delegate"}
tool.execution_complete {... "success": true, "result": {"content": "{\"job\":\"20261202T103102-7c0681\", ..., \"status\":\"done\",\"verdict\":\"PASS\", ...}"}}
--- answer: ZEUS-RESULT: PASS spike/102-interactive-long/results/i1-opencode.opencode.20261202T103102-7c0681.result.md done
```

- Copilot expands `${CLAUDE_PLUGIN_ROOT}` in a legacy plugin's `.mcp.json`,
  and starts plugin servers in the plugin's directory: the path relative to
  the repository root failed. A plugin must locate its server through
  `${CLAUDE_PLUGIN_ROOT}`.

Claude (`scripts/plugin-mcp.sh m1|m2`, `evidence/m1.txt`, `evidence/m2.txt`):

```text
m1 (--strict-mcp-config)  INIT plugins: ['agentheon-spike102-mcp'] + 5 other plugins
                          INIT spike mcp_servers: [] + 0 other servers
                          INIT tools: ['Read'] + 0 other MCP tools
m2 (--safe-mode)          --agent 'agentheon-spike102-mcp:zeus' not found. Available agents: claude, Explore, general-purpose, Plan, web-fetch
```

- With `--strict-mcp-config` the plugin loads but its server does not, as
  documented ("Skip the MCP servers configured in places such as `.mcp.json`,
  `~/.claude.json`, or a plugin", *CLI reference*). Zeus's allowlist then
  holds only `Read`.
- `--safe-mode` also drops the `--plugin-dir` plugin, so it cannot isolate
  the test either.
- Loading the plugin server without `--strict-mcp-config` would also load the
  user's own MCP servers, which this spike may not do. **The live name stays
  UNKNOWN.** The documented form is
  `mcp__plugin_<plugin-name>_<server-name>__<tool-name>`, "where any character
  outside `A-Z`, `a-z`, `0-9`, `_`, and `-` is replaced with `_`" (*MCP →
  Plugin MCP tool names*), and the Claude Code 2.1.331 session that ran this
  spike lists its installed plugins' tools in that form. To check it, the
  user would run (it loads their own MCP servers):

```sh
claude -p --plugin-dir spike/102-interactive-long/plugin-mcp --agent agentheon-spike102-mcp:zeus --model haiku \
  --setting-sources project --max-budget-usd 0.2 --output-format stream-json --verbose -- "List your tools."
```

  and read `tools` in the `init` event.

Codex: `codex plugin --help` loads plugins only through installs, "Install a
plugin from a configured or remote marketplace" (`codex plugin add
<PLUGIN[@MARKETPLACE]>`), after `codex plugin marketplace add <SOURCE>` ("a
local path, owner/repo[@ref], HTTPS Git URL, or SSH Git URL"). Both write the
user's Codex configuration, which this spike may not change, and the spike
plugin is not packaged as a Codex marketplace. **UNKNOWN**; the user would
package `plugin-mcp/` as a Codex marketplace, then run `codex plugin
marketplace add <that path>` and `codex plugin add
agentheon-spike102-mcp@<marketplace>`. A server passed per invocation
(`-c mcp_servers.spike102.*`) is named `mcp__spike102__<tool>` (k2 to k4).

## Deviations and caveats

- `x1` ran #92's script as is, so its two terminals were named `spike92-*`,
  not `spike2-*`. Its result file and raw captures, written under
  `spike/92-cross-harness/`, were moved into this folder afterwards; #92's
  folder is unchanged.
- One `copilot --help` ran without `--no-auto-update` before the first probe.
  It ran the 1.0.118 that #92's auto-update had downloaded; the package cache
  (`~/Library/Caches/copilot/pkg/darwin-arm64/`) still held only 1.0.117 and
  1.0.118, both dated 08:13, before this spike. Every later Copilot call passed
  the flag (and `COPILOT_AUTO_UPDATE=false` for test agents).
- Codex was 0.173.0 here and 0.172.0 in #92; this spike did not update it.
- `l1` first ran with an OpenCode Artemis whose shell rule used the action
  `bash`. OpenCode 2.4.1 calls it `shell` (its built-in explore agent allows
  `{action:"shell"}`, binary strings), so the deity had no shell tool and
  wrote an honest FAIL ("no shell/bash execution tool is available"). That
  run is kept as `evidence/l1-attempt1.txt`; the persona was fixed and `l1`
  rerun.
- `l2` first stopped at 136 s because the script took Zeus's interim mention
  of "the ZEUS-RESULT line" for its answer; it is kept as
  `evidence/l2-attempt1.txt` (it shows the same 120 s auto-background) and
  `l2` was rerun with a stricter match. `d2` was rerun once because its
  timeline listed `d1`'s watchdog marker.
- In `k3`, the deity started by the bridge under Codex ran in the default
  Herdr Core scope, not in this session's (Codex does not pass `HC_*` to MCP
  servers), so `hc ls` here did not show it and it outlived the run. The next
  run (`k4-attempt1`) failed to launch on `name_taken`, and **a bridge
  defect** then killed and removed that terminal by name: its cleanup ran
  even though its own launch had failed. Here the terminal was this spike's
  own deity, but the same defect would kill any job's deity of the same name
  (see #96). Afterwards `hc ls --all` in that scope listed no `spike*`
  terminal. The bridge was fixed (one terminal per job, cleanup by address,
  none after a failed launch), `d0` to `d2` were rerun on it, and `k4` was
  rerun with the scope passed explicitly.
- `c2` first ran with Copilot Zeus pointing at the server that failed to
  start (`spike102/delegate`); it was renamed to `spike102root/delegate` and
  rerun. `m2` (`--safe-mode`) dropped the plugin, so it gives no tool name.
- Long runs held a process-scoped `caffeinate -i -w <pid>` assertion: no
  setting was changed, and it ended with each script.
- The harnesses wrote their own state under the home directory, as they do
  on every run; nothing was configured or installed, and nothing was deleted:
  the seven interactive Zeus sessions (i1, l1 to l4 and two first attempts)
  left transcripts in Claude's projects directory (`--no-session-persistence`
  is print-only); x1's Codex TUI saved one session (`codex exec` ran with
  `--ephemeral`); the Copilot `-p` probes saved their session state; OpenCode
  updated its database and log. The repository's validation (`prek`) created
  or refreshed hook environments in its cache and tried, and failed, to
  install the rumdl hook there.
- The only key sent to a test agent was `hc interrupt` (the stop key) on
  Zeus's own terminal in `l3`, after its screen was read and showed no dialog.
  The "Teach auto mode" dialog of `i1` was not answered.
- Interactive transcripts were read (not changed) from Claude's projects
  directory to record what Zeus saw; only tool calls, tool results, Zeus's
  text and task events are published.
- Repository validation: `prek run --files <new files>` passed every hook
  except rumdl, whose hook environment could not be installed ("there is no
  version of rumdl==0.1.90"); `.rumdl.toml` only includes `docs/**/*.md` and
  `README.md`. `make agents-check crons-check` and `shellcheck -x` pass.

## Reproduce

```sh
spike/102-interactive-long/scripts/zeus-interactive.sh i1    # l1 l2 l3 l4
spike/102-interactive-long/scripts/deadline-stop.sh d1       # d0 d2
spike/92-cross-harness/scripts/cross-harness.sh x1           # then move its outputs out of spike/92
spike/102-interactive-long/scripts/zeus-print.sh x1e         # p0 p1
spike/102-interactive-long/scripts/codex-caller.sh k4        # k0 k1 k2 k3
spike/102-interactive-long/scripts/codex-offline.sh
spike/102-interactive-long/scripts/plugin-mcp.sh m1          # m2 validate
spike/102-interactive-long/scripts/copilot-probe.sh c1       # c2 c3
spike/102-interactive-long/scripts/collect-evidence.sh       # sanitized evidence/*.txt
```

## Updates for the ADR 0007 guarantee table (#91)

The table of #92 (`spike/92-cross-harness/FINDINGS.md`) stands; this spike
changes or adds the following. "Delegate across harnesses" is the `delegate`
MCP tool through the bridge.

| Harness  | Launch a deity as a persona                                                                                       | Restrict tools to read + delegate                                                                                         | Call `delegate` (long tasks)                                                                                                                          |
| -------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| claude   | unchanged; **interactive** `claude --agent` verified in hc (i1); launch it with an explicit `--permission-mode`  | unchanged (partial); `--strict-mcp-config` drops plugin MCP servers, so the allowlist must name the `--mcp-config` tool  | **yes**: sync works interactively (auto-background after 120 s, l1); `-p` needs progress (p1); fails when `MCP_TOOL_TIMEOUT` < task (l2)              |
| copilot  | unchanged (`--no-auto-update` plus `COPILOT_AUTO_UPDATE=false`)                                                    | **No** (verified): `agent` = `task` over every built-in and model-invocable agent, including `explore` with `bash` (c1) | **yes**, as `<server>-<tool>`; sync held 217 s (c3); upper limit UNKNOWN                                                                              |
| codex    | **verified**: TUI (`x1`, trusted checkout, hc status reported since 0.173.0) and `codex exec` (`x1e`)               | unchanged (no)                                                                                                            | **async only**: sync calls die at about 60 s (k3); needs `default_tools_approval_mode` and the Herdr scope passed in the server's `env` (k2, k4)      |
| opencode | unchanged; the shell permission action is `shell`, not `bash` (2.4.1)                                              | unchanged (yes)                                                                                                           | not tested as a caller                                                                                                                                |
| grok     | unchanged                                                                                                         | unchanged                                                                                                                 | not tested                                                                                                                                            |
| hermes   | unchanged (live check out of scope)                                                                               | unchanged (UNKNOWN live)                                                                                                  | not tested                                                                                                                                            |

The `delegate()` contract the table implies: synchronous `delegate` with
progress notifications for Claude, plus `delegate_wait(job, timeout ≤ 40-60 s)`
for every other caller.

## Consequences for the next issues

### #93 — frontmatter schema v2

- Keep #92's rule for the restricted tiers. Copilot is now confirmed
  ineligible for `tier: orchestrator` and `tier: executive`: its `agent` tool
  reaches built-in shell-capable agents (c1).
- Add an expected duration or a deadline to a deity (or to the handoff), so
  the bridge can pick the contract and the watchdog can enforce it: the
  bridge needs a deadline per delegation (AC4), and a long task cannot be
  synchronous for a Codex caller (k3).
- Capability mapping: OpenCode's shell permission is `shell` (an agent with a
  `bash` rule silently gets no shell tool, l1 first attempt); Copilot's
  delegate tool is `<server>/<tool>` in `tools` and `<server>(<tool>)` in an
  allow rule; Codex pre-approves a server's tools with
  `default_tools_approval_mode`.

### #94 — canonical Agent Plugin generator

- If the plugin ships the delegate server, Zeus's rendered `tools` must use
  `mcp__plugin_<plugin>_<server>__delegate` for Claude (documented, live
  UNKNOWN) and `<server>/delegate` for Copilot.
- But `--strict-mcp-config`, the only way to keep the user's own MCP servers
  out of a Claude Zeus, also drops plugin servers (m1). Recommendation:
  generate the server entry in the plugin for Copilot and humans, and have the
  launcher (#97) pass it again with `--mcp-config` + `--strict-mcp-config`
  for Claude, with Zeus's `tools` naming `mcp__<server>__delegate`.
- Server paths go through `${CLAUDE_PLUGIN_ROOT}`: Copilot starts plugin
  servers in the plugin directory (c2), and expands the variable.
- Do not ship a Claude-format agent (with `model: haiku`) where Copilot can
  invoke it through `task` (c2 first attempt).

### #95 — per-runtime manifests and persona adapters

- OpenCode: render `{action: shell, resource: "<command> *"}`; the bash tool
  takes a `timeout` in ms and moves a command that overruns it to the
  background ("Commands still running after their timeout move to the
  background", 2.4.1 binary strings); long commands must pass a large
  `timeout` (l1 passed 900000 and ran 600 s in the foreground).
- Codex: both the TUI and `codex exec` work as a deity; prefer `codex exec
  --ephemeral` (exit is a clean completion signal, x1e). As a caller, the MCP
  server entry needs `default_tools_approval_mode = "approve"` for the
  delegate server and an explicit `env` carrying the Herdr scope (an
  `env_vars` passthrough key exists in the binary; its format is **UNKNOWN**).
- Copilot: launch with `--no-auto-update` **and** `COPILOT_AUTO_UPDATE=false`
  (the flag alone still lets plugins update), `COPILOT_PLUGIN_DIR_ONLY=true`,
  and `--disable-mcp-server` for servers that must stay out.

### #96 — `delegate()` bridge

- **Contract**: keep `delegate` synchronous and add `delegate_start` /
  `delegate_wait(job, timeout)` (AC3). Send `notifications/progress` while a
  call runs: Claude sends a `progressToken` on every `tools/call`, shows the
  message, and aborts a stdio call that is silent for 30 minutes by default
  (p0, p1). Claude, Copilot and Codex all send a `server/discover` request
  before `initialize`; a "method not found" error is enough, as here.
- **Cancellation**: read stdin on its own thread and kill the deity on
  `notifications/cancelled`; Claude sends it on a wall-clock timeout and on
  `Esc` (l2, l3) but **not** on an idle abort (p0), and Codex sent none when
  it gave up (k3). The deadline and the watchdog are therefore the only
  guarantee against orphans.
- **Deadline**: measure it on `CLOCK_MONOTONIC`, never Python's
  `time.monotonic()` on macOS; check it before the verdict; bound every
  subprocess; run an outer watchdog process that kills the deity at deadline
  plus grace; report `deadline_exceeded` with any late verdict and the
  pauses seen (d1). Host sleep was #92's cause; holding a power assertion
  during a delegation, or documenting that a sleeping laptop stretches every
  delegation, is a launcher decision.
- **One terminal per job**: the first version named the deity's terminal
  `spike2-<harness>-<deity>`; a second launch to the same deity then failed
  on `name_taken` and its cleanup killed the first job's terminal (k4's first
  attempt). Name the terminal per job, keep the address `hc run --json`
  returns, use it for `wait`, `kill`, `rm` and the watchdog, and never clean
  up after a failed launch. The bridge here was fixed that way and `d0` to
  `d2` were rerun on it; the other runs used the first version.
- **Herdr scope**: do not rely on inherited `HC_*` variables. Codex strips
  them, and the deity then lands in another Herdr Core scope where nobody
  sees or removes it (k3). Resolve the scope explicitly and record it in the
  job.
- **Durable jobs**: in async mode the job lives in the bridge process, which
  dies with its caller; write a job file and let `delegate_wait` re-attach
  after a restart, and add `delegate_cancel(job)`.
- **Gate verdict**: the strict one-line parser held again: a deity without
  its tool wrote an honest FAIL (l1 first attempt), and no screen was parsed.

### #97 — `agentheon up`

- Start Zeus interactively with `hc run --bg --name <name> --cwd <repo>
  --no-notify -- claude --agent <plugin>:zeus ...` and the prompt in argv;
  watch it with `hc wait` (Claude reports `working` while a background MCP
  task runs) and read the verdict from the result file only.
- Pass `--permission-mode` explicitly: an inherited auto mode opened a
  "Teach auto mode" dialog after the first turn (i1).
- There is no per-invocation spending cap for an interactive Claude Zeus
  (`--max-budget-usd` is print-only and silently accepted); Copilot has
  `--max-ai-credits` (minimum 30). Document the gap or cap at the account.
- Check up front: Codex project trust (needed for the TUI; not tested for
  `codex exec` in an untrusted checkout), Copilot folder trust for workspace
  MCP servers, and that the Herdr Core scope the bridge will use is the one
  Zeus runs in.
- `--setting-sources project` does not keep the user's `~/.claude/CLAUDE.md`
  out, and a client mod's MCP instructions still reached Zeus (i1): Zeus is
  isolated by its tool allowlist, not by its context.
