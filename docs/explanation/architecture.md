<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Pantheon architecture

Agentheon is seven independent agents that run on one Hermes Agent host, one
per area of a life: Zeus maintains open source projects, Hestia runs the home,
Ploutos keeps the finances and the paperwork, Asclépios looks after sport and
health, Apollon after hobbies and culture, Athéna after knowledge and career,
and Iris writes the morning briefing. This page explains why the agents are cut
that way, how they fit together, and why there is so little code around them.

## An agent is a Hermes agent

Hermes Agent 1.0 calls a **profile** an agent: an isolated home under
`~/.hermes/profiles/<name>/` with its own `config.yaml`, `.env`, `SOUL.md`,
memory, skills and sessions. Agentheon adds nothing to that model. Each
directory under `agents/` becomes one Hermes agent, and `SOUL.md` is its system
prompt.

The persona comes from the repository; the model, the keys and the memories stay
on the host. `hermes profile create` gives a new agent the host's model and
provider keys, and `hermes profile install` lays the persona over it. The
distribution owns only `SOUL.md`, so `hermes profile update` can refresh a
persona as often as you like without resetting an agent's model, its keys or
what it remembers.

## Why one agent per life domain

The split follows one rule: **separate agents where memory, credentials or
scheduled jobs differ; one agent where context must be shared.**

Planning, building, testing and reviewing a change all need the same
repository, the same context and the same credentials, so they belong to one
agent: Zeus, the maintainer. An earlier Agentheon split them into five agents
that handed work to each other, which only cut one context into five.

Family, money, health and open source share almost nothing, and some of what
they hold must not travel. A family calendar has no business in the memory of
an agent that writes public release notes. Each domain gets its own agent, and
so its own memory and its own keys: what one agent learns stays with it.

That is also why every `SOUL.md` is generic. The facts that make an agent
useful — names, schedules, health, money — live in its memory on the host,
never in this public repository.

## One Telegram bot per agent

Each agent has its own Telegram bot. Its token and its allowlist sit in the
agent's own `.env`, which no distribution owns, so an update never touches
them. The bot you write to is the agent you talk to: there is no router to get
wrong.

The host runs one multiplexing gateway, the Hermes 1.0 default. It serves every
agent that is not parked, each with its own bots and credentials, and refuses a
bot token that two agents share. There is no gateway to start per agent.
[Set up one Telegram bot per agent](../how-to/set-up-telegram-bots.md) has the
steps.

## How Iris builds the briefing

Iris owns no domain. She asks the others, and each one decides what to share:

```mermaid
flowchart LR
  U[Owner] --> I[Iris]
  I -->|one message_agent call| Z[Zeus]
  I --> H[Hestia]
  I --> P[Ploutos]
  I --> A[Asclépios]
  I --> AP[Apollon]
  I --> AT[Athéna]
  Z & H & P & A & AP & AT -.what each chooses to share.-> I
```

In a Bot Chat, Hermes gives an agent the `message_agent` tool and injects the
roster of teammates into its system prompt. Iris sends one call to all six
agents at once. Each answers from its "When Iris asks" section: today's events
and deadlines, but not a diagnosis, a balance or a family conflict. Their
answers come back to Iris together, and she merges them into one briefing.

Iris never reads another agent's memory, files or accounts. Reading the sources
herself would need every domain's credentials, and undo the isolation the split
is for.

`message_agent` exists only in an agent's canonical Bot Chat, in the Agents
view. A Telegram chat, a terminal session opened with `hermes -p iris chat`, or
a scheduled job cannot reach the other agents, so the full briefing happens in
Iris' Bot Chat.

## Why the agents appear in the Agents view

The Desktop app and the Webapp list every agent of the host in their Agents
view. Each agent gets a canonical, persistent chat titled "Bot Chat", created
the first time you click it. The view reads its presentation from
`ui_meta.hermes-bots` in the agent's `profile.yaml`: the installer writes a
title, a description and a color there once, and the Agents view owns them from
then on.

That block also marks the host as Agents-managed, which is one of the two
conditions for `message_agent`.

## The boundaries every agent shares

Every `SOUL.md` ends with the same **Non-Negotiable Boundaries** section: scope,
confirmation before irreversible actions, least privilege, evidence over claims.
The section is copied into each persona because a distribution owns whole files;
`hack/validate-agents.sh` fails when one copy drifts from the others.

Hestia, Ploutos and Asclépios add boundaries of their own above it: no medical,
legal or tax verdict, a pointer to a professional instead, and confirmation
before any outbound message, booking or payment.

## Why an old agent is deleted, not updated

`hermes profile update` refreshes the persona and keeps the memories. That is
what you want for a new version of the same agent, and exactly what you do not
want when its domain changes: the old memories would follow the new persona.
An agent whose domain changed is exported, deleted and installed again, and the
installer refuses to lay a new persona over an agent installed for another
domain.

## What is deliberately not here

- **A router.** No agent hands work to another; only Iris asks, and only for
  the briefing.
- **A work agent.** An employer's data would go through a personal Telegram
  bot.
- **Least-privilege toolsets.** Iris is told not to act on a domain; nothing
  prevents it yet.
- **Crons and vendored skills.** Each agent starts with Hermes' bundled skills.
  Scheduled work and extra skills come back in Hermes' own formats
  (`cron/jobs.json`, `skills/`) when a concrete need calls for them.

The decision records are [ADR-0008](../decisions/0008-hermes-native-agents.md)
and [ADR-0009](../decisions/0009-life-domain-agents.md).
