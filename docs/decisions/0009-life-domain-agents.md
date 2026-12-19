---
adr: 0009
status: ✅ Accepted
deciders: Nicolas Lamirault
consulted:
informed:
date: 2026-12-18
spdx-license: Apache-2.0
---

# ADR-0009: Seven Independent Life-Domain Agents

> **Supersedes** [ADR-0001](0001-zeus-as-sole-orchestrator.md) (Zeus as the sole
> orchestrator) and the five-agent roster of
> [ADR-0008](0008-hermes-native-agents.md), with Zeus' routing through the plan,
> build, test and review gates. The rest of ADR-0008 stands: each agent is a
> native Hermes agent installed from a distribution under `agents/<slug>/`.

## Context

ADR-0008 split one domain, software engineering, into five role agents: Zeus
routed, Athena planned, Hephaestus built, Artemis tested and Argus reviewed,
and they handed work to each other with `message_agent`.

Each Hermes agent is a separate home with its own `.env`, memory, sessions and
messaging bots. Each agent gets its own Telegram bot, so the five roles became
five bots for one conversation, and Zeus routed what the choice of a chat
already routes. The roles also share everything: the plan, the code, the tests
and the review all need the same repository, the same context and the same
credentials.

The other areas of a life are the opposite. Family, money, health and open
source share almost nothing, and some of what they hold must not travel
between them: a family calendar has no business in the memory of an agent that
writes public release notes.

## Considered Options

1. **Seven agents, one per life domain**, each with its own Telegram bot and
   its own memory, and one morning briefing agent that asks the others.
2. **Keep the five role agents** for software, and add the life domains beside
   them: twelve agents, twelve bots.
3. **One generalist agent** that covers every domain in one memory.

## Pros and Cons

### 1. Seven life-domain agents

- ✅ Memory, credentials and scheduled jobs stay inside the domain that owns
  them.
- ✅ One chat per domain: the bot you write to is the routing.
- ✅ The software roles share one context again, in one maintainer.
- ❌ Zeus' changes no longer pass through separate agents for build, test and
  review: one agent checks its own work.
- ❌ A briefing across domains needs an agent that asks the others.

### 2. Five role agents plus the life domains

- ✅ Keeps independent review gates for code.
- ❌ Five bots for one conversation about code, and a router for it.
- ❌ Twelve agents to tune, install and keep safe.

### 3. One generalist agent

- ✅ One bot, one memory, no coordination at all.
- ❌ Health, money and family facts share one memory with public open source
  work, and every credential sits in one `.env`.
- ❌ One persona has to hold every boundary at once.

## Decision

We will use **Option 1**. The split criterion: **separate agents where memory,
credentials or scheduled jobs differ; one agent where context must be shared.**
Plan, build, test and review share all of it, so they become one maintainer.
Family and open source share nothing, so they become two agents with isolated
memories.

| Agent     | Slug        | Domain                                                                                                            |
| --------- | ----------- | ----------------------------------------------------------------------------------------------------------------- |
| Zeus      | `zeus`      | Open source maintenance: plan, build, test, security review, CI/CD, releases, dependencies, triage, communication |
| Hestia    | `hestia`    | Family and home: calendar, school, holidays, meals, groceries, repairs, reminders                                 |
| Ploutos   | `ploutos`   | Finances and paperwork: budget, taxes, invoices, insurance, contracts, administrative deadlines                   |
| Asclépios | `asclepios` | Sport and health: training, workout log, sleep, nutrition, medical appointments                                   |
| Apollon   | `apollon`   | Hobbies and culture: reading, music, films, games, travel, outings                                                |
| Athéna    | `athena`    | Knowledge and career: tech watch, learning, reading notes, talks, blog, website, CV                               |
| Iris      | `iris`      | Morning briefing: one daily summary across the other domains                                                      |

- **Zeus** is an open source maintainer. It no longer routes: it plans, builds,
  tests and reviews its own changes, and runs CI/CD, releases, dependency
  updates, triage and communication.
- **Every `SOUL.md` stays generic.** No names, and no health, financial or
  family facts: those live in each agent's memory on the host.
- **Hestia, Ploutos and Asclépios** carry boundaries of their own above the
  shared ones: no medical, legal or tax verdict (they point to a professional),
  and confirmation before any outbound message, booking or payment. Hestia
  talks to its owner only.
- **`handoffs` is gone** from the README frontmatter, the validator and the
  website: no agent hands work to another.
- **One Telegram bot per agent.** The token and the allowlist go in the agent's
  own `.env` (`TELEGRAM_BOT_TOKEN`, `TELEGRAM_ALLOWED_USERS`), which a
  distribution never owns. The host's one multiplexing gateway serves every
  agent's bot under that agent's own credentials, and refuses a token two
  agents share. See [Set up one Telegram bot per agent](../how-to/set-up-telegram-bots.md).
- **No work agent.** An employer's data would go through a personal Telegram
  bot.

### How Iris gathers the briefing

Iris **asks each agent with `message_agent`**: one call to all six targets
(`target="zeus,hestia,ploutos,asclepios,apollon,athena"`), which counts as one
hop of the exchange and wakes Iris once with every answer. Each agent's
`SOUL.md` has a "When Iris asks" section that says what it shares and what it
keeps back. Iris builds the briefing from those answers alone.

Iris does **not** read the sources herself. That would give her every domain's
credentials and memories, and undo the isolation this decision is for.

`message_agent` exists only in an agent's canonical Bot Chat on an
Agents-managed install. Checked against Hermes Agent v1.0.7: the tool refuses
any other session, so a Telegram chat with Iris, a terminal session or a cron
job cannot gather from the other agents. The briefing is built in Iris' Bot
Chat, in the Agents view.

### Upgrading a host

`hermes profile update` and a reinstall keep an agent's memories and sessions.
An agent whose domain changed (`zeus`, `athena`) or whose slug an older profile
used (`hestia`, `iris` before ADR-0008) is exported, deleted and installed
again, so its old memories do not leak into the new persona. `hack/install.sh`
skips such an agent and says so.

## Consequences

### Positive

- ✅ A leak in one domain stays in that domain: each agent holds only its own
  memories and credentials.
- ✅ Each bot is a direct line to one domain, with no router in between.
- ✅ The installer refuses to lay a new persona over an old agent's memories.

### Negative

- ❌ A scheduled morning briefing pushed to Telegram is not possible with
  `message_agent` on Hermes Agent 1.0.7: it runs only in Iris' Bot Chat.
- ❌ Telegram bot chats are not end-to-end encrypted, so the health and finance
  agents' Telegram conversations go through Telegram's servers.
- ❌ Zeus reviews its own changes. The review is a step of its persona, not a
  separate agent with a separate context.

### Neutral

- ↔️ The shared "Non-Negotiable Boundaries" section still calls every agent a
  software-engineering agent. Rewording it is a separate change: every copy
  must change at once.
- ↔️ Avatars are still colors in the Agents view.

## References

- [ADR-0001](0001-zeus-as-sole-orchestrator.md) — Zeus as the sole orchestrator (superseded)
- [ADR-0008](0008-hermes-native-agents.md) — Five agents as native Hermes agent profiles
- [Pantheon architecture](../explanation/architecture.md)
- [Set up one Telegram bot per agent](../how-to/set-up-telegram-bots.md)
- Hermes Agent docs (v1.0.7): Telegram, Running many gateways at once, Agents
  (Bot Mode), Agent Distributions
