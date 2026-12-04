# Spike #92 — Cross-Harness Delegation

Throwaway spike for issue #92 (epic #90, ADR 0007 in #91). **Not meant to be
merged.** It changes nothing outside this folder. Results: [FINDINGS.md](FINDINGS.md).

## Layout

| Path         | What                                                                              |
| ------------ | --------------------------------------------------------------------------------- |
| `plugin/`    | Claude plugin `agentheon-spike92`: dummy zeus → hera → artemis, two test skills   |
| `.opencode/` | The same three deities as OpenCode agents, plus spike-local OpenCode config       |
| `personas/`  | Codex persona file (Artemis) and a Grok-format Zeus                               |
| `handoffs/`  | Handoff files following `team/handoff-template.md` section 1                      |
| `fixtures/`  | Files the dummy gate checks (`gate: open` / `gate: closed`)                       |
| `results/`   | Verdict files written by the deities (template section 2)                         |
| `bridge/`    | `delegate()` MCP server prototype backed by Herdr Core (`hc`), and its MCP config |
| `scripts/`   | The scripts that produced every result in FINDINGS.md                             |
| `evidence/`  | Sanitized excerpts; `evidence/raw/` is gitignored                                 |

## Run

Run from the Herdr App (Herdr Core terminal, `HC_TERMINAL_ID` set). Each script
starts its agents in `hc` terminals named `spike92-*` and removes them.
Nothing is installed: plugins, agents and MCP servers are passed per
invocation or read from this folder.

```sh
spike/92-cross-harness/scripts/claude-native.sh c1
spike/92-cross-harness/scripts/cross-harness.sh x3
spike/92-cross-harness/scripts/personas-live.sh o1
spike/92-cross-harness/scripts/codex-offline.sh
spike/92-cross-harness/scripts/collect-evidence.sh
```
