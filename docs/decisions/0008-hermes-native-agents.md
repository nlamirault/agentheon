---
adr: 0008
status: ✅ Accepted
deciders: Nicolas Lamirault
consulted:
informed:
date: 2026-12-18
spdx-license: Apache-2.0
---

# ADR-0008: Five Agents as Native Hermes Agent Profiles

> **Partly superseded by [ADR-0009](0009-life-domain-agents.md) (2026-12-18).**
> The five-agent roster and Zeus' routing through the plan, build, test and
> review gates are replaced by seven independent life-domain agents. The rest
> stands: native Hermes agents, one distribution per agent, the installer and
> the Agents view metadata.
>
> **Supersedes** ADR-0004 (executive tier), ADR-0005 (multiplex cron gateway),
> ADR-0006 (Zeus as sole messenger) and ADR-0007 (harness-agnostic pantheon on
> Herdr). Those records were removed from the tree; read them in the git history.

## Context

Agentheon had grown to 28 deities in two tiers, a generator (`agentheon.sh`)
that wrote every profile's `config.yaml` and `SOUL.md`, a canonical Agent Plugin
with per-runtime manifests for five harnesses, a `delegate()` MCP bridge in Rust
and a Herdr launcher. Most of that machinery existed to work around gaps that
Hermes Agent 1.0 now fills natively:

- **The Agents view.** The Desktop app and the Webapp list every agent
  (profile) of a host in an Agents roster, each with a persistent Bot Chat. The
  roster reads its presentation (title, description, color) from
  `ui_meta.hermes-bots` in the agent's `profile.yaml`.
- **Agent-to-agent messaging.** In a Bot Chat, an agent calls
  `message_agent(target=…)` to hand work to a teammate, and the teammate's
  final reply comes back to the sender. The teammate roster is injected into
  every Bot Chat's system prompt.
- **One gateway for all agents.** Multiplexing is on by default: the host
  gateway serves every unparked agent.
- **Distributions.** `hermes profile install <dir>` installs an agent from a
  directory holding a `distribution.yaml`, and `hermes profile update <agent>`
  refreshes it later without touching memories, sessions, keys or `config.yaml`.

Twenty-eight agents were also more than one person could tune, test or reason
about.

## Considered Options

1. **Restart on native Hermes ≥ 1.0 with five agents**, one distribution per
   agent, and drop every harness other than Hermes.
2. **Keep the generator and the bridge**, and port them to Hermes 1.0.
3. **Adopt a third-party Hermes plugin** (for example Bot Forge) that creates
   agents from a chat request.

## Pros and Cons

### 1. Native Hermes, five agents

- ✅ No code of our own between the agent files and Hermes, except a small,
  idempotent installer.
- ✅ The agents appear in the Agents view and message each other with tools
  Hermes maintains.
- ✅ `hermes profile update` refreshes a persona without resetting the agent's
  model or keys.
- ❌ Only Hermes runs the pantheon: Claude Code, Codex, Copilot, Grok and
  OpenCode lose their persona adapters.
- ❌ No least-privilege toolsets per agent yet: Zeus is told not to write code,
  not prevented from doing it.

### 2. Port the generator and the bridge

- ✅ Keeps cross-harness delegation.
- ❌ Keeps thousands of lines that duplicate what Hermes now does, and a
  generator that overwrites `config.yaml` on every run.

### 3. Third-party plugin

- ✅ Agents created from one sentence.
- ❌ Agents are born from model tool calls, not from versioned files, and the
  plugin writes undocumented Desktop metadata that may change between releases.

## Decision

We will use **Option 1**. Agentheon is five agents — Zeus, Athena, Hephaestus,
Artemis and Argus — each a directory under `agents/` holding:

- `SOUL.md`, the persona, ending with the shared "Non-Negotiable Boundaries"
  section, identical in every agent;
- `distribution.yaml`, a Hermes distribution manifest that owns only `SOUL.md`
  and itself;
- `README.md`, the card the website and the installer read.

`hack/install.sh`, run on the Hermes host, does for each agent:

1. `hermes profile create <slug>` when the agent is new, so it gets the host's
   model and provider keys and shares its logins;
2. `hermes profile install agents/<slug> --force`, which lays the distribution
   over it and records the source for `hermes profile update`;
3. `hermes profile describe <slug> --text …`, the role other agents read;
4. a one-time `ui_meta.hermes-bots` block in `profile.yaml`, after which the
   Agents view owns that presentation.

Zeus routes through `message_agent` in its Bot Chat and runs the gates in order:
Athena plans, Hephaestus builds, Artemis tests, Argus reviews.

## Consequences

### Positive

- ✅ The repository holds only what is ours: five personas and an installer.
- ✅ An edit made in the Agents view (title, avatar, section) survives a
  reinstall.

### Negative

- ❌ Crons, vendored skills and the website's routing matrix are gone. Each comes
  back only when a concrete need does, in Hermes' native format
  (`cron/jobs.json`, `skills/`).
- ❌ `message_agent` exists only in an agent's canonical Bot Chat: a plain
  `hermes -p zeus chat` session cannot delegate.

### Neutral

- ↔️ Avatars are colors for now. The Agents view takes a PNG, JPEG or WebP
  avatar, not the SVG marks the website uses.

## References

- [ADR-0001](0001-zeus-as-sole-orchestrator.md) — Zeus as the sole orchestrator
- [ADR-0009](0009-life-domain-agents.md) — Seven independent life-domain agents
- [Pantheon architecture](../explanation/architecture.md)
- Hermes Agent docs: Agents (Bot Mode), Profiles, Agent Distributions,
  Multi-profile gateways (v1.0.7)
