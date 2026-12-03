<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Smoke-Test the Plugin in Each Harness

This guide checks that each harness installs the Agentheon plugin from its
marketplace, loads its skills and finds the deity personas that
`hack/gen-manifests.sh` renders. Each check runs against an isolated config
home, so your own harness settings stay untouched. Most checks make no model
call; the few that do are marked.

The formats are described in
[Per-runtime files](../reference/plugin.md#per-runtime-files).

## Before you start

- Run `make plugin` (both generators), then `make manifests-check`.
- Never log in, trust a folder or approve a permission dialog during these
  checks. If a harness asks, stop: that check is UNKNOWN until an operator
  does it on purpose.

Work from a copy of the checkout, so that no harness writes into your clone:

```bash
export AGENTHEON="$PWD"
export SMOKE="$(mktemp -d)"
rsync -a --exclude .git --exclude node_modules --exclude target "$AGENTHEON"/ "$SMOKE/repo/"
```

## Claude Code

```bash
claude plugin validate "$SMOKE/repo/plugins/agentheon"
claude plugin validate "$SMOKE/repo"
export CLAUDE_CONFIG_DIR="$SMOKE/claude"
claude plugin marketplace add "$SMOKE/repo"
claude plugin install agentheon@agentheon
claude plugin details agentheon@agentheon
unset CLAUDE_CONFIG_DIR
```

Expect `Validation passed with warnings` twice (the only manifest warning is
the missing `version`; the plugin directory checks also warn about a missing
icon), then `Skills (93)` and `Agents (28)` in the component inventory.
Zeus is `claude --agent agentheon:zeus`.

## Codex

```bash
export CODEX_HOME="$SMOKE/codex"
mkdir -p "$CODEX_HOME"
codex plugin marketplace add "$SMOKE/repo"
codex plugin add agentheon@agentheon
codex plugin list
codex debug prompt-input -c 'model="gpt-6.2-sol"' \
  -c "model_instructions_file=\"$SMOKE/repo/plugins/agentheon/codex/artemis.md\"" "Reply OK" \
  | grep -c 'You are Artemis, The Hunter of the Agentheon'
unset CODEX_HOME
```

Expect `agentheon@agentheon  installed, enabled`, and a non-zero count: the
persona replaced Codex's built-in instructions. `codex debug prompt-input`
renders the model input without calling the model; the same output lists the
plugin's skills. Codex hosts specialists only, so `codex/zeus.md` does not
exist.

## GitHub Copilot CLI

```bash
export COPILOT_HOME="$SMOKE/copilot" COPILOT_AUTO_UPDATE=false
copilot --no-auto-update plugin marketplace add "$SMOKE/repo"
copilot --no-auto-update plugin install agentheon@agentheon
copilot --no-auto-update plugin list
unset COPILOT_HOME
```

Expect `Installed 93 skills` and `agentheon@agentheon (enabled)`.

To see the personas, Copilot needs a session, so a model call (one short
prompt, with your own login):

```bash
COPILOT_PLUGIN_DIR_ONLY=true COPILOT_AUTO_UPDATE=false copilot --no-auto-update \
  --plugin-dir "$SMOKE/repo/plugins/agentheon" --agent agentheon:artemis \
  --no-custom-instructions --disable-builtin-mcps --no-ask-user \
  --output-format json -p "Reply with the single word OK." \
  | grep -o '"agentName":"[^"]*"' | sort -u
```

Expect `"agentName":"agentheon:artemis"`. The `session.custom_agents_updated`
event lists 21 agents, every specialist, with their `model` and `tools`.

## Grok Build

```bash
export GROK_HOME="$SMOKE/grok"
mkdir -p "$GROK_HOME"
grok plugin validate "$SMOKE/repo/plugins/agentheon"
grok plugin marketplace add "$SMOKE/repo" --leader-socket "$GROK_HOME/leader.sock"
printf '[plugins]\npaths = ["%s"]\n' "$SMOKE/repo/plugins/agentheon" >> "$GROK_HOME/config.toml"
grok inspect --json --leader-socket "$GROK_HOME/leader.sock" \
  | jq -c '.plugins[] | select(.name == "agentheon") | {trusted, provides}'
unset GROK_HOME
```

Expect `Plugin manifest is valid`, `Added marketplace`, and
`"provides":{"skills":93,"agents":28,…}` with `"trusted":false`: Grok loads
the skills only once the operator trusts the plugin, and then also exposes the
28 Claude Code agents ([known gap](../reference/plugin.md#known-gap-grok-loads-the-claude-code-agents)).

The persona check makes a model call (one short prompt, with your own login).
Grok ignores a missing `--agent` file silently, so check that it exists first:

```bash
test -f "$SMOKE/repo/plugins/agentheon/grok/artemis.md" && \
  grok -p "Reply with the single word OK." \
    --agent "$SMOKE/repo/plugins/agentheon/grok/artemis.md" \
    --max-turns 1 --no-memory --debug-file "$SMOKE/grok-debug.txt" >/dev/null
grep -o 'tools allowlist[^"]*' "$SMOKE/grok-debug.txt"
```

Expect `tools allowlist applied agent=artemis`. A line with `unmappable` would
mean Grok fell back to its full toolset.

## OpenCode

```bash
export OPENCODE_CONFIG_DIR="$SMOKE/repo/plugins/agentheon/opencode"
mkdir -p "$SMOKE/opencode-project" && cd "$SMOKE/opencode-project"
opencode debug config --standalone
opencode debug agents --standalone | jq -r '.[] | select(.id == "zeus") | .mode'
```

Expect the rendered `opencode.json` as the only config document, and
`primary`. `opencode debug agents` lists the 28 deities with their permission
rules after OpenCode's defaults.

Skills come through the `opencode/skills` link. Checking them needs a model
call; a free OpenCode model costs nothing:

```bash
opencode run --standalone --agent hygieia --model opencode/hy4-flash-free \
  "Use your skill tool to load the skill named code-simplification, then reply with its first heading."
unset OPENCODE_CONFIG_DIR
```

Expect the skill's first heading. A skill whose `SKILL.md` sets
`disable-model-invocation: true` (`go-review-code`, `zig-review-code`) is not
offered to the model.

## Hermes

Hermes keeps its profiles (`./agentheon.sh install`, see
[Install the pantheon](install-the-pantheon.md)); `hack/gen-manifests.sh`
renders nothing for it. Its task argv is
`hermes -p <slug> chat --oneshot --query=<task>`.

## Last results

Run on 2026-12-03 from this branch, macOS arm64.

| Harness  | Version           | Install and skills                               | Persona                                                                                   |
| -------- | ----------------- | ------------------------------------------------ | ----------------------------------------------------------------------------------------- |
| claude   | 2.1.331           | PASS: 93 skills, 28 agents                       | PASS: `agentheon:<slug>` listed by `claude plugin details`                                |
| codex    | codex-cli 0.173.0 | PASS: installed, enabled; skills in the prompt   | PASS: `debug prompt-input` starts with the persona                                        |
| copilot  | 1.0.118           | PASS: 93 skills                                  | PASS: `agentheon:artemis` selected, 21 agents; the account's plan routed to another model |
| grok     | 1.0.97            | PASS: 93 skills, untrusted; UNKNOWN once trusted | PASS: allowlist applied; `bash` recognized but not enabled in a headless run              |
| opencode | 2.4.1             | PASS: skills offered through the link            | PASS: 28 agents, Zeus `primary`                                                           |
| hermes   | 2026.9.24         | Unchanged by #95                                 | Unchanged by #95                                                                          |
