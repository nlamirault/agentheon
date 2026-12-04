<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Agent Catalog and Profile Schema

> **Reference** — factual and comprehensive. The canonical source is each
> `agents/*/README.md` file; this page mirrors it for quick lookup.

## Agent catalog

Each agent is one Greek deity. The pantheon is **two-tier**: Zeus (the sole
entrypoint) routes to an **executive** who owns a domain, and each executive
delegates down to its **specialists**, who own one domain each and do the work.

### Orchestrator & executives

| Agent    | Tier         | Title          | Domain                    | Model    |
| -------- | ------------ | -------------- | ------------------------- | -------- |
| Zeus     | orchestrator | The King       | Routing & Coordination    | deep     |
| Gaia     | executive    | The Foundation | Vision & Company Strategy | deep     |
| Hyperion | executive    | The Overseer   | Technology Strategy       | deep     |
| Hera     | executive    | The Sovereign  | Operations & Delivery     | deep     |
| Hades    | executive    | The Treasurer  | Finance & Capital         | deep     |
| Peitho   | executive    | The Persuader  | Marketing & Growth        | standard |
| Tyche    | executive    | The Fortune    | Revenue & Sales           | standard |

### Specialists

Each specialist is delegated to by the executive that owns its domain.

| Agent      | Title           | Domain                         | Model    | Executive     |
| ---------- | --------------- | ------------------------------ | -------- | ------------- |
| Kairos     | The Opportune   | Product & Prioritization       | deep     | Gaia / Tyche  |
| Athena     | The Strategist  | Architecture & Planning        | deep     | Hyperion      |
| Hephaestus | The Builder     | Implementation                 | standard | Hyperion      |
| Artemis    | The Hunter      | Testing & QA                   | standard | Hyperion      |
| Argus      | The Watcher     | Security & Review              | deep     | Hyperion      |
| Asclepius  | The Healer      | Debugging & Incident Response  | deep     | Hyperion      |
| Themis     | The Arbiter     | Compliance & Governance        | standard | Hera          |
| Prometheus | The Forethinker | AI & ML Engineering            | deep     | Hyperion      |
| Demeter    | The Cultivator  | Data & Database Engineering    | standard | Hyperion      |
| Helios     | The All-Seeing  | Observability & SRE            | standard | Hera          |
| Hestia     | The Keeper      | DevOps & Infrastructure        | standard | Hyperion      |
| Hygieia    | The Purifier    | Code Health & Refactoring      | standard | Hyperion      |
| Aphrodite  | The Aesthete    | Frontend & UX                  | standard | Peitho        |
| Aglaea     | The Adornment   | Design & Design Systems        | standard | Peitho        |
| Apollo     | The Chronicler  | Documentation & Knowledge      | standard | Hera          |
| Iris       | The Messenger   | Open Source & Community        | standard | Hera          |
| Plutus     | The Provider    | FinOps & Cost Engineering      | standard | Hades         |
| Poseidon   | The Navigator   | Networking & Connectivity      | standard | Hyperion      |
| Atlas      | The Bearer      | Performance Engineering        | standard | Hyperion      |
| Nemesis    | The Enforcer    | Release & Supply Chain         | standard | Hera          |
| Daedalus   | The Artificer   | Developer Experience & Tooling | standard | Hyperion      |

## Profile frontmatter schema

Every `agents/<name>/README.md` opens with YAML frontmatter:

| Field          | Type   | Description                                                                                                                                                                                                 |
| -------------- | ------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `name`         | string | Deity display name (e.g. `Athena`).                                                                                                                                                                         |
| `title`        | string | Epithet / role (e.g. `The Strategist`).                                                                                                                                                                     |
| `domain`       | string | The single domain this agent owns.                                                                                                                                                                          |
| `tier`         | enum   | `orchestrator` / `executive` / `specialist` (optional; default `specialist`).                                                                                                                               |
| `emoji`        | string | Glyph used in the showcase and profile.                                                                                                                                                                     |
| `color`        | hex    | Accent color for the showcase card.                                                                                                                                                                         |
| `model`        | enum   | Model tier: `deep`, `standard` or `fast`. `agentheon.toml` maps it to a model per harness.                                                                                                                  |
| `capabilities` | list   | `delegate`, `read`, `write`, `shell`, `web`. `agentheon.toml` maps each to the harness's native tools. Orchestrator and executive: `delegate` and `read` only.                                              |
| `harness`      | enum   | Optional: `claude`, `codex`, `copilot`, `grok`, `opencode` or `hermes`. Unset resolves to the caller's harness at run time; orchestrator and executive only on `claude`, `opencode` or `hermes` (ADR-0007). |
| `tagline`      | string | The deity's myth mapped to the domain.                                                                                                                                                                      |
| `order`        | int    | Sort order in the showcase.                                                                                                                                                                                 |
| `reasoning`    | enum   | `high` / `medium` / `low`.                                                                                                                                                                                  |
| `tone`         | string | How the agent communicates.                                                                                                                                                                                 |
| `handoffs`     | list   | Agents this one may route work to (routing edges).                                                                                                                                                          |
| `does`         | list   | Concrete in-scope tasks.                                                                                                                                                                                    |
| `does_not`     | list   | Explicit out-of-scope boundaries.                                                                                                                                                                           |
| `skills`       | list   | Named skills the agent draws on.                                                                                                                                                                            |

A deity that declares `harness:` is **pinned** to it: it is left out of the
native subagent allowlists of every other harness (Claude Code's `Agent(...)`,
OpenCode's `subagent` rules), and a caller there reaches it through the
bridge's `delegate` tool ([Delegation allowlist](plugin.md#delegation-allowlist)).
Artemis is pinned to `codex`; every other deity inherits its caller's harness.

`hack/validate-agents.sh` checks `model`, `capabilities` and `harness` against
[`agentheon.toml`](../../agentheon.toml). That file holds, per harness, the model
for each tier, the native tools for each capability, the deity tiers the harness
may host, its launch command, the interactive session the launcher starts where
that command is headless (`interactive`), how a deity receives a task (`task`)
and where its persona file is (`persona`, `persona_env`), plus the default
harness (`hermes`)
and the plugin name (`plugin`). See
[ADR-0007](../decisions/0007-harness-agnostic-pantheon.md) and
[What the launcher and the bridge read](plugin.md#what-the-launcher-and-the-bridge-read).

## Team files

| File                       | Purpose                                               |
| -------------------------- | ----------------------------------------------------- |
| `team/company.md`          | Shared team context: who we are, conventions.         |
| `team/workflow.md`         | The plan→build→test→review loop and quality gates.    |
| `team/handoff-template.md` | Format for handing work to another agent.             |
| `team/routing.md`          | Generated routing matrix (domain → agent + handoffs). |

## Profile generator

`hack/gen-hermes-profiles.sh` turns each `agents/*/README.md` into a Hermes profile.

| Env var                       | Default                                    | Purpose                                          |
| ----------------------------- | ------------------------------------------ | ------------------------------------------------ |
| `HERMES_HOME`                 | `~/.hermes`                                | Profiles root parent.                            |
| `MODEL_DEEP`                  | `agentheon.toml` `[harness.hermes.models]` | Concrete id for `model: deep`.                   |
| `MODEL_STANDARD`              | `agentheon.toml` `[harness.hermes.models]` | Concrete id for `model: standard`.               |
| `MODEL_FAST`                  | `agentheon.toml` `[harness.hermes.models]` | Concrete id for `model: fast`.                   |
| `MODEL_OPUS` / `MODEL_SONNET` | *(unset)*                                  | Older names for `MODEL_DEEP` / `MODEL_STANDARD`. |

The generator derives each profile's Hermes toolsets from its `capabilities`
through `[harness.hermes.capabilities]`, framed per tier by
`[harness.hermes.toolsets]`: a specialist also gets `hermes-cli` and `memory`,
while Zeus and the executives get only `orchestration` and `files`.

Outputs: `$HERMES_HOME/profiles/<name>/SOUL.md` (managed block + preserved
custom additions) and `$HERMES_HOME/team/company/` (seeded shared context and
regenerated `routing.md`).

`hack/gen-plugin.sh` renders the same profiles into the committed
[canonical Agent Plugin](plugin.md) (`plugins/agentheon/`), mapping `model`,
`capabilities` and `handoffs` through `[harness.claude.*]`.
`hack/gen-manifests.sh` renders them again as the
[persona adapters](plugin.md#persona-adapters) of Codex, GitHub Copilot, Grok
Build and OpenCode, through each harness's `[harness.<id>.*]` tables, for the
tiers the harness may host.

## Engineering conventions

- **Conventional Commits** with a scope: `feat(zeus): ...`.
- **DCO sign-off** on every commit: `git commit -s`.
- **SPDX license headers** on every file (enforced by hawkeye pre-commit).
- Pre-commit hooks must pass: whitespace, shebang/exec, secrets, license.
