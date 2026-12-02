# Spike #102 — Interactive Zeus and Long Delegations

Throwaway follow-up of spike #92 for issue #102 (epic #90, ADR 0007 in #91).
**Not meant to be merged.** It changes nothing outside this folder, and it
leaves `spike/92-cross-harness/` as it was. Results: [FINDINGS.md](FINDINGS.md).

## Layout

| Path          | What                                                                                       |
| ------------- | ------------------------------------------------------------------------------------------ |
| `bridge/`     | `delegate_mcp.py` (the #92 bridge extended), `watchdog.py`, `mcp.json` for `--mcp-config`  |
| `plugin/`     | Claude plugin `agentheon-spike102`: a dummy Zeus that routes through `delegate`            |
| `plugin-mcp/` | Plugin `agentheon-spike102-mcp`: the same server shipped in `.mcp.json`, plus Copilot Zeus |
| `.opencode/`  | OpenCode Artemis: reads, writes, and may run only `bash fixtures/long-task.sh *`           |
| `personas/`   | Codex Artemis persona (for `codex exec`)                                                   |
| `handoffs/`   | Handoff files following `team/handoff-template.md` section 1                               |
| `fixtures/`   | The gate fixture and `long-task.sh`, the harmless long task (sleep, then a marker file)    |
| `results/`    | Verdict files written by the deities (template section 2)                                  |
| `scripts/`    | The scripts that produced every result in FINDINGS.md                                      |
| `evidence/`   | Sanitized excerpts; `evidence/raw/` is gitignored                                          |

## Bridge contracts

`SPIKE102_MODE=sync` (default): `delegate(deity, harness, handoff)` blocks
until the deity's result file holds one verdict line, as in #92.
`SPIKE102_MODE=async`: `delegate(...)` returns `{"job": ..., "status":
"running"}` at once; `delegate_wait(job, timeout)` blocks at most `timeout`
seconds and returns `running` or the final outcome.

Other settings: `SPIKE102_DEADLINE` (seconds, default 900),
`SPIKE102_WATCHDOG_GRACE` (default 15), `SPIKE102_PROGRESS_EVERY` (seconds
between `notifications/progress`, 0 to turn off, default 30), `SPIKE102_TAG`
(a label copied into every log line).

## Run

Run from the Herdr App (Herdr Core terminal, `HC_TERMINAL_ID` set). Each script
starts its agents in `hc` terminals named `spike2-*`, at most two at a time,
and removes them. Nothing is installed: plugins, agents and MCP servers are
passed per invocation or read from this folder.

```sh
spike/102-interactive-long/scripts/zeus-interactive.sh i1   # l1 l2 l3 l4
spike/102-interactive-long/scripts/deadline-stop.sh d1      # d0 d2
spike/92-cross-harness/scripts/cross-harness.sh x1          # #92's script, run as is
spike/102-interactive-long/scripts/zeus-print.sh x1e        # p0 p1
spike/102-interactive-long/scripts/codex-caller.sh k4       # k0 k1 k2 k3
spike/102-interactive-long/scripts/copilot-probe.sh c1      # c2
spike/102-interactive-long/scripts/plugin-mcp.sh m1         # m2 validate
spike/102-interactive-long/scripts/codex-offline.sh
spike/102-interactive-long/scripts/collect-evidence.sh
```
