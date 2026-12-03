<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Canonical Agent Plugin

> **Reference** — factual and comprehensive. The canonical source is
> `hack/gen-plugin.sh` (`hack/gen-plugin.sh --help`) and the decision record
> [ADR-0007](../decisions/0007-harness-agnostic-pantheon.md).

`plugins/agentheon/` packages the whole pantheon for harnesses other than
Hermes: every deity as an agent file, and every vendored skill once.
`hack/gen-plugin.sh` generates it from `agents/*/README.md`,
[`agentheon.toml`](../../agentheon.toml) and `team/baseline-contract.md`. The
output is committed, because marketplaces install from git; `agents/` stays the
only hand-edited source. Never edit `plugins/agentheon/` by hand: run
`make plugin`.

## Layout

```text
plugins/agentheon/
├── plugin.json         # Agent Plugins 1.0.0 manifest
├── agents/
│   └── <slug>.md       # one Claude Code subagent per deity
└── skills/
    └── <name>/         # each vendored skill once: SKILL.md, references/, scripts/, …
```

| Path          | Format                                                         | Read by                                                          |
| ------------- | -------------------------------------------------------------- | ---------------------------------------------------------------- |
| `plugin.json` | [Agent Plugins](https://agent-plugins.org/) 1.0.0 manifest     | Agent Plugins clients, such as GitHub Copilot CLI                |
| `skills/`     | [Agent Skills](https://agentskills.io/specification)           | Agent Plugins clients; Claude Code (its default `skills/`)       |
| `agents/`     | Claude Code subagent files, outside the Agent Plugins 1.0 core | Claude Code (its default `agents/`), with no manifest of its own |

- **Agent Plugins 1.0.0** (specification tag `v1.0.0` of
  `agentplugins/agent-plugins-spec`) defines two portable components,
  `skills/` and `mcp.json`, and no portable agents. 1.1.0 is a working draft;
  the manifest targets 1.0.0.
- **Claude Code** reads its own manifest from `.claude-plugin/plugin.json`, and
  loads the standard layout (`agents/`, `skills/`) when there is none; the root
  `plugin.json` is not its manifest. The plugin name then comes from the
  marketplace entry, or from the directory name with `--plugin-dir`: the
  directory must stay `agentheon`, so that a deity resolves as
  `agentheon:<slug>` (`claude --agent agentheon:<slug>`).
- **GitHub Copilot CLI** reads a root `plugin.json` that declares an Agent
  Plugins `$schema` as an Agent Plugins plugin: it loads `skills/`, and custom
  agents only from `com.github.copilot/agents/`, so it does not load `agents/`.
  Copilot agent files are part of the per-runtime adapters
  ([#95](https://github.com/nlamirault/agentheon/issues/95)).

## Manifest

The Agent Plugins manifest schema is closed: only `$schema`, `name`, `version`,
`description`, `author`, `homepage`, `repository`, `license`, `keywords` and
`extensions` are allowed.

| Field         | Value                                                          |
| ------------- | -------------------------------------------------------------- |
| `$schema`     | `https://agent-plugins.org/schemas/1.0.0/plugin.schema.json`   |
| `name`        | `agentheon`                                                    |
| `description` | What the pantheon is.                                          |
| `author`      | `name` only.                                                   |
| `homepage`    | The GitHub repository.                                         |
| `repository`  | The GitHub repository.                                         |
| `license`     | `Apache-2.0`                                                   |
| `keywords`    | Discovery tags.                                                |

There is no `version`: release-please versions the repository, and a version in
the manifest would drift on every release. There is no `mcp.json` yet: the
`delegate()` bridge ([#96](https://github.com/nlamirault/agentheon/issues/96))
adds its server through `emit_mcp_config` in the generator.

## Agent files

`agents/<slug>.md` is a Claude Code subagent: YAML frontmatter, then the system
prompt. The frontmatter starts on line 1, with no SPDX header above it.

| Field         | From the deity's frontmatter | Rendered as                                                                                                       |
| ------------- | ---------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `name`        | `name`                       | The slug. Claude Code namespaces it as `agentheon:<slug>`.                                                        |
| `description` | `domain`, `tagline`          | `"<domain> — <tagline>"`, the same text as the Hermes profile description.                                        |
| `model`       | `model`                      | The model of the tier in `[harness.claude.models]`: `deep` → `opus`, `standard` → `sonnet`, `fast` → `haiku`.     |
| `tools`       | `capabilities`, `handoffs`   | The native tools of each capability in `[harness.claude.capabilities]`, in the canonical capability order.        |
| `skills`      | `skills`                     | `agentheon:<name>` for each skill the deity vendors. A skill it does not vendor is not preloaded (a warning).     |

Not rendered: `color` (Claude Code takes named colors only, the frontmatter has
hex values), the reasoning level, and `permissionMode`, `mcpServers` and
`hooks`, which Claude Code ignores for plugin subagents.

### Delegation allowlist

A deity with the `delegate` capability gets `Agent(...)` with an explicit list,
never a bare `Agent` (a bare `Agent` lets a nested deity spawn
`general-purpose`, which has a shell, ADR-0007), and the bridge's cross-harness
tool:

```yaml
tools: Agent(agentheon:gaia, agentheon:hades, …), mcp__agentheon__delegate, Read, Grep, Glob
```

| Deity                              | Allowlist                                                       |
| ---------------------------------- | --------------------------------------------------------------- |
| Zeus (`tier: orchestrator`)        | Every deity reachable through `handoffs`, transitively.         |
| An executive (`tier: executive`)   | Its direct `handoffs`.                                          |
| A specialist                       | No `Agent` tool: it has no `delegate` capability.               |

- Claude Code enforces the `Agent(...)` list on the main thread only
  (`claude --agent`), and that list binds every nested level; a subagent's own
  list is ignored. So Zeus names every deity below it, and an executive's list
  applies when it is launched as the main thread. Under a Claude Zeus, the
  two-tier rule of [ADR-0004](../decisions/0004-executive-tier.md) is a prompt
  rule (ADR-0007).
- `mcp__agentheon__delegate` is the `delegate` tool of the bridge
  ([#96](https://github.com/nlamirault/agentheon/issues/96)) when the launcher
  ([#97](https://github.com/nlamirault/agentheon/issues/97)) passes its server
  as `agentheon` with `--mcp-config`. A server shipped in the plugin would be
  named after the plugin as well; ADR-0007 records that name as unverified.

### Skills

Claude Code cannot scope skills per agent: `skills:` preloads the full
`SKILL.md` of each listed skill into the agent's context at startup, and is the
only per-agent mechanism (ADR-0007). The preload costs context: the deity with
the most skills preloads about 100 KB. A deity has no `Skill` tool, since no
capability maps to one.

### Prompt

The body is the text of the Hermes profile, in one file, from the shared
helpers of `hack/lib-frontmatter.sh`:

1. **SOUL** (`soul_block`): Identity, Style, Avoid, Under Pressure,
   Disagreement, Blind Spots and Defaults, derived from the persona fields.
2. **Baseline contract**: the section of `team/baseline-contract.md` between
   its `CONTRACT` markers, verbatim. The generator fails when an agent file
   does not contain it byte for byte.
3. **Operating guide** (`operating_guide`): You do, You do not, Hand off to,
   Shared context, Recommended skills and the finalization gate. The shared
   context points at `team/` of the repository, not at a Hermes home.
4. **README body**: the prose of `agents/<slug>/README.md`, as written.

The generator reflows parts 1 and 3 into lint-clean Markdown (blank lines
around blocks, 80-column lines, the guide's H1 as an H2) without changing a
word; parts 2 and 4 are copied as they are.

## Skills directory

- Every `agents/<slug>/skills/<name>/` that holds a `SKILL.md` is copied once to
  `skills/<name>/`, modes kept; the first deity in slug order supplies it.
- Two deities that vendor different content under one name (any file, or an
  executable bit) fail the generator, which names both directories.
- A `SKILL.md` whose `name:` differs from its directory fails the generator:
  Agent Plugins clients skip a skill that does not conform to Agent Skills.
- In a git work tree the files come from git (tracked and untracked, never
  ignored), so a local render matches CI.

## Drift check

`hack/gen-plugin.sh --check` renders the plugin into a temporary directory and
fails on any difference with `plugins/agentheon/`: a changed, extra or missing
file, a changed executable bit, or an agent file without the baseline contract.
A path git ignores there, such as a Finder `.DS_Store`, is never committed and
is skipped.

| Where      | How                                                                      |
| ---------- | ------------------------------------------------------------------------ |
| Make       | `make plugin-check`, part of `make agents-check`                         |
| CI         | `Plugin in sync` step of the `Agents` workflow (runs on `plugins/**`)    |
| pre-commit | `agents-plugin` hook                                                     |

The agent files and `plugin.json` pass the repository's hooks. The skill copies
under `plugins/agentheon/skills/` are excluded from pre-commit, `hawkeye`,
`taplo` and `rumdl`, like `agents/*/skills/`: they are vendored third-party
content and must stay byte-identical to their source.

## Not in this plugin

- Per-runtime manifests and persona adapters (`.claude-plugin/plugin.json`,
  `com.github.copilot/agents/`, OpenCode, Codex and Grok files):
  [#95](https://github.com/nlamirault/agentheon/issues/95).
- The `delegate()` MCP server entry:
  [#96](https://github.com/nlamirault/agentheon/issues/96).
- The launcher: [#97](https://github.com/nlamirault/agentheon/issues/97).

## See also

- [Agent catalog and profile schema](agents.md) — the frontmatter the plugin is
  rendered from.
- [Scripts reference](scripts.md#hackgen-pluginsh--generate-the-canonical-agent-plugin)
  — `hack/gen-plugin.sh` usage.
- [ADR-0007: Harness-agnostic pantheon](../decisions/0007-harness-agnostic-pantheon.md)
