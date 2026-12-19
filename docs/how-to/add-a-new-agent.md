<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Add a new agent to the pantheon

This guide adds an eighth agent, for example **Demeter** for the garden and the
plants. An agent is one directory under `agents/`.

Add an agent for a new life domain: one whose memory, credentials or scheduled
jobs differ from every existing agent's. Work that shares context with an
existing domain belongs in that agent instead
([ADR-0009](../decisions/0009-life-domain-agents.md)).

## 1. Create the directory

```bash
mkdir agents/demeter
cp agents/hestia/avatar.svg agents/demeter/avatar.svg
```

Change the color, the name and the title in `avatar.svg` to the agent's.

## 2. Write the card: `README.md`

The website and the installer read its frontmatter. Every key below is required
except `tone`, `does` and `does_not`.

```markdown
---
name: Demeter
title: The Grower
domain: Garden & Plants
emoji: "🌾"
color: "#97a24e"
tagline: Goddess of the harvest. Keeps the garden growing.
order: 8
tone: Patient and seasonal; plans by the calendar of the soil.
does:
  - Plan sowing, planting and harvests by season.
  - Keep the watering and care reminders.
does_not:
  - Buy plants or tools without confirmation.
---

Demeter keeps the garden and the house plants growing through the seasons.
```

## 3. Write the persona: `SOUL.md`

The first line is `# <name> — <domain>`. Copy the structure of an existing
agent such as Apollon: who the agent is, how it works, a "When Iris asks"
section that says what it shares with the morning briefing and what it keeps
back, and its own boundaries if the domain needs them. Keep it generic: no
names, and no health, financial or family facts. Those live in the agent's
memory on the host.

End the file with the **Non-Negotiable Boundaries** section, copied verbatim
from another agent's `SOUL.md`. An agent's own boundaries go in a section
above it, never after it.

## 4. Write the manifest: `distribution.yaml`

```yaml
name: demeter
version: 1.0.0 # x-release-please-version
description: "Garden & Plants — Goddess of the harvest. Keeps the garden growing."
hermes_requires: ">=1.0.0"
author: "Nicolas Lamirault"
license: "Apache-2.0"
distribution_owned:
  - SOUL.md
  - distribution.yaml
```

Add the file to `extra-files` in `.github/release-please-config.json`, so its
version follows the releases.

## 5. Tell Iris

Add the agent to the table in `agents/iris/SOUL.md`, and its slug to the
`target` list of Iris' `message_agent` call. Iris asks only the agents her
persona names.

## 6. Validate and install

```bash
make agents-validate
make install AGENT=demeter
make update            # pushes Iris' new SOUL.md
```

The new agent appears in the Agents view.

## 7. Give it a Telegram bot

Create its bot and write its token and your user ID into its `.env`: see
[Set up one Telegram bot per agent](set-up-telegram-bots.md).
