<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Canonical Agent Plugin

> **Reference** — factual and comprehensive. The canonical sources are
> `hack/gen-plugin.sh` and `hack/gen-manifests.sh` (`--help`) and the decision
> record [ADR-0007](../decisions/0007-harness-agnostic-pantheon.md).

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
├── mcp.json            # Agent Plugins 1.0.0 MCP configuration: the delegate() bridge
├── agents/
│   └── <slug>.md       # one Claude Code subagent per deity
├── skills/
│   └── <name>/         # each vendored skill once: SKILL.md, references/, scripts/, …
│                       # per-runtime files, hack/gen-manifests.sh (see below):
├── .claude-plugin/     # Claude Code manifest
├── com.github.copilot/ # Copilot custom agents
├── codex/              # Codex personas
├── grok/               # Grok personas
└── opencode/           # OpenCode config dir
```

`hack/gen-plugin.sh` owns `plugin.json`, `mcp.json`, `agents/` and `skills/`;
`hack/gen-manifests.sh` owns the per-runtime files and the marketplaces at the
repository root ([Per-runtime files](#per-runtime-files)).

| Path          | Format                                                         | Read by                                                           |
| ------------- | -------------------------------------------------------------- | ----------------------------------------------------------------- |
| `plugin.json` | [Agent Plugins](https://agent-plugins.org/) 1.0.0 manifest     | Agent Plugins clients, such as GitHub Copilot CLI                 |
| `mcp.json`    | Agent Plugins 1.0.0 MCP configuration                          | Agent Plugins clients: GitHub Copilot CLI, Codex; not Claude Code |
| `skills/`     | [Agent Skills](https://agentskills.io/specification)           | Agent Plugins clients; Claude Code (its default `skills/`)        |
| `agents/`     | Claude Code subagent files, outside the Agent Plugins 1.0 core | Claude Code (its default `agents/`), with no manifest of its own  |

- **Agent Plugins 1.0.0** (specification tag `v1.0.0` of
  `agentplugins/agent-plugins-spec`) defines two portable components,
  `skills/` and `mcp.json`, and no portable agents. 1.1.0 is a working draft;
  the manifest targets 1.0.0.
- **Claude Code** reads its own manifest from `.claude-plugin/plugin.json`
  (rendered by `hack/gen-manifests.sh`) and loads the standard layout
  (`agents/`, `skills/`); the root `plugin.json` is not its manifest. A deity
  resolves as `agentheon:<slug>` (`claude --agent agentheon:<slug>`).
- **GitHub Copilot CLI** reads a root `plugin.json` that declares an Agent
  Plugins `$schema` as an Agent Plugins plugin: it loads `skills/`, and custom
  agents only from `com.github.copilot/agents/` (Copilot CLI changelog:
  "Agent Plugins spec plugins now read commands/, agents/, rules/,
  hooks/hooks.json, lsp.json, and extensions/ only under com.github.copilot/"),
  so it does not load `agents/`.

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
the manifest would drift on every release.

## MCP configuration

`mcp.json` declares the `delegate()` bridge
([#96](https://github.com/nlamirault/agentheon/issues/96)) as the stdio server
`agentheon`: command `agentheon-bridge` (on `PATH`, `make bridge-install`),
arguments `serve`. Its `$schema` is
`https://agent-plugins.org/schemas/1.0.0/mcp.schema.json`, the version of
`plugin.json`, as the specification requires. An installed plugin has no
checkout above it, so the bridge reads the checkout from `AGENTHEON_ROOT` and
the deities' working directory from `AGENTHEON_WORKDIR`; which harness loads
the file, and its limits, are in
[Plugin MCP entry](bridge.md#plugin-mcp-entry).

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

| Deity                              | Allowlist                                                                    |
| ---------------------------------- | ---------------------------------------------------------------------------- |
| Zeus (`tier: orchestrator`)        | Every deity reachable through `handoffs`, transitively, but a pinned deity.  |
| An executive (`tier: executive`)   | Its direct `handoffs`, but a pinned deity.                                   |
| A specialist                       | No `Agent` tool: it has no `delegate` capability.                            |

A **pinned deity** declares a `harness:` other than `claude`, such as Artemis
(`harness: codex`). It is left out of every `Agent(...)` list, so it never runs
as a native Claude Code subagent: a caller reaches it through
`mcp__agentheon__delegate`, and the bridge starts it in its own harness. The
bridge lets Zeus delegate to the same set as before the filter, every deity
reachable through `handoffs`
([Who may delegate to whom](bridge.md#who-may-delegate-to-whom)). A deity whose
every target is pinned elsewhere gets no `Agent` tool, only the bridge's.

- Claude Code enforces the `Agent(...)` list on the main thread only
  (`claude --agent`), and that list binds every nested level; a subagent's own
  list is ignored. So Zeus names every deity below it, and an executive's list
  applies when it is launched as the main thread. Under a Claude Zeus, the
  two-tier rule of [ADR-0004](../decisions/0004-executive-tier.md) is a prompt
  rule (ADR-0007).
- The same filter applies to OpenCode's `subagent` rules
  ([Persona adapters](#persona-adapters)). Copilot, Codex and Grok host
  specialists only, which list no subagents.
- `mcp__agentheon__delegate` is the `delegate` tool of the bridge
  ([#96](https://github.com/nlamirault/agentheon/issues/96)) when the launcher
  (`hack/launch.sh`, [#97](https://github.com/nlamirault/agentheon/issues/97))
  passes its server as `agentheon` with `--mcp-config`. Claude Code 2.1.331
  does not load the plugin's `mcp.json` (it reads a plugin's `.mcp.json`), so
  the plugin adds no second server, under another tool name, in Claude.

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
   context points at `team/` of the repository, not at a Hermes home. For a
   deity with the `delegate` capability, a handoff pinned to another harness
   than the one rendered ends with a note: it runs in that harness, never as a
   native subagent, and is reached through the `delegate` tool of the
   `agentheon` MCP server. The Hermes profiles get no such note: Hermes has no
   bridge ([#98](https://github.com/nlamirault/agentheon/issues/98)).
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

The agent files, `plugin.json` and `mcp.json` pass the repository's hooks. The
skill copies under `plugins/agentheon/skills/` are excluded from pre-commit,
`hawkeye`, `taplo` and `rumdl`, like `agents/*/skills/`: they are vendored
third-party content and must stay byte-identical to their source.

## Per-runtime files

`hack/gen-manifests.sh` ([#95](https://github.com/nlamirault/agentheon/issues/95))
renders what each harness needs beside the canonical plugin, from
`plugins/agentheon/plugin.json`, `agents/*/README.md` and `agentheon.toml`.
Never edit them by hand: run `make manifests` (`make plugin` runs both
generators).

### Marketplaces

The marketplace files sit at the **repository root**, not in
`plugins/agentheon/`: a harness adds a marketplace from a repository
(`<harness> plugin marketplace add nlamirault/agentheon`, or a local checkout)
and reads its index at that root, and each entry points at `./plugins/agentheon`
relative to it. Every marketplace is named `agentheon` and lists one plugin,
`agentheon`.

| File                               | Read by                                                      | Plugin source                                 |
| ---------------------------------- | ------------------------------------------------------------ | --------------------------------------------- |
| `.claude-plugin/marketplace.json`  | Claude Code; Codex, Copilot and Grok as a fallback           | `"./plugins/agentheon"`                       |
| `.agents/plugins/marketplace.json` | Codex (first of its paths)                                   | `{"source": "local", "path": …}` and a policy |
| `.github/plugin/marketplace.json`  | GitHub Copilot CLI, before `.claude-plugin/marketplace.json` | `"./plugins/agentheon"`                       |
| `.grok-plugin/marketplace.json`    | Grok Build ("the index Grok reads", Grok's plugin docs)      | `{"type": "local", "path": …}`                |

None of them carries a version, for the same reason as `plugin.json`:
`claude plugin validate` warns about it, and `--strict` fails on that warning
only.

### Plugin manifests

Each harness picks one manifest in the plugin directory. Verified with a
manifest of another `name` in each location (`copilot plugin list` with
`--plugin-dir`, `codex plugin add` from a local marketplace, `grok plugin
validate`):

| Harness                    | Order of the manifests it reads                                            | Used here                    |
| -------------------------- | -------------------------------------------------------------------------- | ---------------------------- |
| Claude Code 2.1.331        | `.claude-plugin/plugin.json`; the root `plugin.json` is never its manifest | `.claude-plugin/plugin.json` |
| GitHub Copilot CLI 1.0.118 | `plugin.json`, then `.github/plugin/plugin.json`, then `.claude-plugin/`   | `plugin.json`                |
| Codex 0.173.0              | `plugin.json`, then `.codex-plugin/plugin.json`                            | `plugin.json`                |
| Grok Build 1.0.97          | `plugin.json`, then `.grok-plugin/plugin.json`, then `.claude-plugin/`     | `plugin.json`                |

So only `.claude-plugin/plugin.json` is rendered: the Agent Plugins
`plugin.json` of `hack/gen-plugin.sh` wins over a `.github/plugin/plugin.json`
or a `.codex-plugin/plugin.json`, which would never be read. Codex installs the
plugin as version `1.0.0` when its manifest has none.

### Persona adapters

A harness that does not load the Claude Code agent files gets its own persona
per deity, at the `persona` path of its `[harness.<id>]` table, and only for a
deity whose tier it may host (`eligible_tiers`). Each persona carries the same
prompt as `agents/<slug>.md`, rendered for its harness (the bridge note of a
pinned handoff, [Prompt](#prompt)); the model comes from
`[harness.<id>.models]` and the tools from `[harness.<id>.capabilities]`.

| Harness  | Path                                        | Deities        | Format                                                                                     |
| -------- | ------------------------------------------- | -------------- | ------------------------------------------------------------------------------------------ |
| copilot  | `com.github.copilot/agents/<slug>.agent.md` | 21 specialists | Copilot custom agent: `name`, `description`, `model`, `tools` (Copilot aliases).           |
| codex    | `codex/<slug>.md`                           | 21 specialists | The prompt alone, for `-c model_instructions_file=<file>`; the launch passes `-m <model>`. |
| grok     | `grok/<slug>.md`                            | 21 specialists | Grok agent: `tools`, `disallowedTools: [search_tool, use_tool]`, `mcpInheritance: none`.   |
| opencode | `opencode/agents/<slug>.md`                 | all 28         | OpenCode agent: `mode`, `model` and an ordered `permissions` list.                         |

- **Copilot** resolves a file as `agentheon:<slug>`
  (`copilot --agent agentheon:<slug>`) and never sees a Claude-format agent
  with `model: haiku`.
- **Codex** cannot restrict tools (ADR-0007): the persona is the prompt only.
- **Grok** falls back to its full toolset when one `tools` name is unknown; the
  integration tools are denied because connected MCP servers reach past the
  allowlist (#92 g1, g2).
- **OpenCode** reads the directory named by `OPENCODE_CONFIG_DIR`
  (`persona_env` in `agentheon.toml`) instead of `~/.config/opencode`:
  - `opencode.json` sets `default_agent` to Zeus, since the TUI has no
    `--agent` flag, and `experimental.subagent_depth` to the longest native
    chain (Zeus → executive → specialist, 2).
  - `skills` is a link to `../skills`: OpenCode resolves a relative `skills`
    config path from its working directory, not from the config file, so a
    link keeps one copy of the skills. A skill whose `SKILL.md` sets
    `disable-model-invocation: true` is not offered to the model.
  - Each agent denies everything first, then allows its capabilities'
    permission actions, last match winning. `delegate` allows the deity's
    direct `handoffs` only, as `subagent` rules, minus a handoff pinned to
    another harness: OpenCode enforces them at every level, so the two-tier
    rule of ADR-0004 holds for native subagents. Each vendored skill is
    allowed by name.
  - `delegate` also allows the bridge's four tools, which OpenCode names
    `<server>_<tool>` and matches as a permission action with resource `*`
    (OpenCode docs, "MCP servers" and "Permissions"): `agentheon_delegate`,
    `agentheon_delegate_start`, `agentheon_delegate_wait` and
    `agentheon_delegate_cancel`, the asynchronous pair because OpenCode's
    tool-call timeout as a caller is untested. An MCP rule cannot name a
    target, and the bridge sees the session's caller, so for bridge calls the
    two-tier rule is a prompt rule here too (ADR-0007, amendment of
    2026-12-04). `opencode debug agents --standalone` (opencode 2.4.1) lists
    the rules. `shell` allows any command: the frontmatter
    lists no command to narrow it to `<command> *`.
  - `.env` files: after each read and write action (`read`, `grep`, `glob`,
    `edit`), `*.env` and `*.env.*` are denied and `*.env.example` allowed, as
    OpenCode's own defaults do for `read`. A rule matches the path a tool
    targets, so it keeps `read` and `edit` off a `.env` file and stops a
    `grep` or `glob` aimed at one. It does not stop a `grep` over a directory
    that holds one: in opencode 2.4.1 such a grep returned a `.env` line, and
    still did with `.env` gitignored when it passed `include: ".*"`. A deity
    with `shell` can read any file. Keeping secrets out of reach in OpenCode
    rests on the baseline contract and on the working directory, not on these
    rules.
  - Zeus is `mode: primary`; every other deity is `mode: all`, so the bridge
    can start it with `opencode run --agent` and a caller can spawn it.

### Known gap: Grok loads the Claude Code agents

Grok reads the root `plugin.json` and counts `agents/` as plugin subagents:
`grok inspect --json` lists `"provides": {"skills": 93, "agents": 28}` for the
untrusted plugin, Zeus and the executives included, with Claude model aliases.
Grok's plugin docs say a trusted plugin loads its agents as
`<plugin>:<agent>`; that step was not run, since trusting is the operator's
decision. Grok cannot host those tiers
(ADR-0007). A Grok manifest cannot point it elsewhere, since the root
`plugin.json` wins, and a Grok-only directory with a linked `skills/` loads no
skill. The launcher ([#97](https://github.com/nlamirault/agentheon/issues/97))
and the bridge ([#96](https://github.com/nlamirault/agentheon/issues/96)) never
start an ineligible tier on Grok, and `grok/<slug>.md` exists for specialists
only. ADR-0007 records the gap in its guarantee table.

### What the launcher and the bridge read

`agentheon.toml` carries what fills each launch argv:

| Key           | Where       | Fills                                                                                                                                                                                                               |
| ------------- | ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `plugin`      | root        | `{plugin}`: `agentheon`.                                                                                                                                                                                            |
| `persona`     | per harness | `{persona}`: the path, relative to the Agentheon checkout (the bridge's `--root`), `{slug}` filled.                                                                                                                 |
| `persona_env` | per harness | Environment for the launch; `{root}` is the absolute path of the checkout.                                                                                                                                          |
| `task`        | per harness | Argv appended to `launch` for a headless task; `{task}` is the task, as one argument, after `--` or bound as `--<option>={task}`, so a task starting with `-` is never a flag (`validate-agents.sh` enforces it).   |
| `[.models]`   | per harness | `{model}` (Codex's launch), from the deity's tier.                                                                                                                                                                  |
| `interactive` | per harness | Launcher only: the argv of a session the operator steers, where `launch` is headless (`codex exec`, `opencode run`). Same placeholders; one with no `{slug}` and no `{persona}` starts the harness's default agent. |

The bridge reads every one of them but `interactive`, on each call
([Launch argv](bridge.md#launch-argv)), and refuses a deity whose `persona`
file is missing before anything starts. The OpenCode `launch` passes
`--standalone`: a running OpenCode background service keeps its own config and
ignores `OPENCODE_CONFIG_DIR`.

The launcher, [`hack/launch.sh`](scripts.md#hacklaunchsh--start-a-deity-from-herdr),
reads every key but `task`: it runs `interactive`, else `launch`, with
`launch_env` and `persona_env`, fills `{plugin}`, `{slug}`, `{persona}`,
`{model}` and `{root}` (the absolute path of the checkout), and refuses a
deity whose `persona` file is missing. For Claude Code and Copilot it loads
this plugin with `--plugin-dir`, so neither needs it installed.

## Not in this plugin

- The launcher: `hack/launch.sh`
  ([#97](https://github.com/nlamirault/agentheon/issues/97),
  [Start the pantheon from Herdr](../how-to/start-the-pantheon-from-herdr.md)).
- The bridge binary: `make bridge-install` puts it on `PATH`
  ([bridge reference](bridge.md#usage)).

## See also

- [Agent catalog and profile schema](agents.md) — the frontmatter the plugin is
  rendered from.
- [Scripts reference](scripts.md#hackgen-pluginsh--generate-the-canonical-agent-plugin)
  — `hack/gen-plugin.sh` and `hack/gen-manifests.sh` usage.
- [Smoke-test the plugin in each harness](../how-to/smoke-test-each-harness.md)
  — install and persona checks, with their last results.
- [ADR-0007: Harness-agnostic pantheon](../decisions/0007-harness-agnostic-pantheon.md)
