<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Agent catalog and file reference

## Catalog

| Agent                                            | Slug        | Domain                  | Boundaries of its own                                         |
| ------------------------------------------------ | ----------- | ----------------------- | ------------------------------------------------------------- |
| ⚡ [Zeus](../../agents/zeus/README.md)           | `zeus`      | Open Source Maintenance | Red-team bounds; confirms before push, merge or release       |
| 🔥 [Hestia](../../agents/hestia/README.md)       | `hestia`    | Family & Home           | Owner only; no verdict; confirms outbound, bookings, payments |
| 💰 [Ploutos](../../agents/ploutos/README.md)     | `ploutos`   | Finances & Paperwork    | No verdict; confirms outbound, payments; keeps no credentials |
| ⚕️ [Asclépios](../../agents/asclepios/README.md) | `asclepios` | Sport & Health          | No verdict; emergencies first; confirms outbound, bookings    |
| 🎭 [Apollon](../../agents/apollon/README.md)     | `apollon`   | Hobbies & Culture       | Confirms bookings and purchases                               |
| 🦉 [Athéna](../../agents/athena/README.md)       | `athena`    | Knowledge & Career      | Confirms publishing; no employer data                         |
| 🌈 [Iris](../../agents/iris/README.md)           | `iris`      | Morning Briefing        | Asks, never digs; acts on no domain                           |

"No verdict" means no medical, legal or tax verdict: the agent gives general
information and points to a professional. Every agent also carries the shared
Non-Negotiable Boundaries.

## Agent directory

Each agent is a directory `agents/<slug>/`. The slug is the Hermes agent
(profile) name: lowercase letters, digits and dashes.

| File                | Read by                                   | Installed into the Hermes agent |
| ------------------- | ----------------------------------------- | ------------------------------- |
| `README.md`         | the website, `hack/install.sh`            | no                              |
| `SOUL.md`           | Hermes (the agent's system prompt)        | yes, owned by the distribution  |
| `distribution.yaml` | `hermes profile install` / `update`       | yes, owned by the distribution  |
| `avatar.svg`        | the website                               | no                              |

## What stays on the host

These live in the installed agent, `~/.hermes/profiles/<slug>/`, never in this
repository. A distribution never owns them, so `make install` and `make update`
leave them alone.

| Path          | Holds                                                                         |
| ------------- | ----------------------------------------------------------------------------- |
| `.env`        | Provider keys, `TELEGRAM_BOT_TOKEN` and `TELEGRAM_ALLOWED_USERS`              |
| `config.yaml` | The model and provider                                                        |
| `memories/`   | What the agent knows about its owner: names, schedules, health, money, family |
| `sessions/`   | Conversations                                                                 |

## `README.md` frontmatter

| Key        | Required | Used for                                                                 |
| ---------- | -------- | ------------------------------------------------------------------------ |
| `name`     | yes      | Display name; the Agents view title; the first line of `SOUL.md`.        |
| `title`    | yes      | Epithet shown on the website, e.g. "The Strategist".                     |
| `domain`   | yes      | One-line domain; first half of the Hermes description.                   |
| `emoji`    | yes      | Website card.                                                            |
| `color`    | yes      | `#rrggbb` accent: website and Agents view.                               |
| `tagline`  | yes      | Agents view description; second half of the Hermes description.          |
| `order`    | yes      | Position on the website.                                                 |
| `tone`     | no       | Website.                                                                 |
| `does`     | no       | Website.                                                                 |
| `does_not` | no       | Website.                                                                 |

## `SOUL.md`

- The first line is `# <name> — <domain>`.
- It stays generic: no names, and no health, financial or family facts.
- Every agent but Iris has a "When Iris asks" section: what it shares with the
  morning briefing, and what it keeps back.
- An agent's own boundaries go in a section of their own, above the shared one.
- The file ends with the `## Non-Negotiable Boundaries` section. It must be
  identical in every agent: `hack/validate-agents.sh` compares them.
- No license header: the whole file becomes the agent's system prompt.

## `distribution.yaml`

A [Hermes Agent distribution manifest](https://hermes-agent.nousresearch.com/docs/user-guide/profile-distributions).

| Key                  | Value                                                         |
| -------------------- | ------------------------------------------------------------- |
| `name`               | the slug                                                      |
| `version`            | the release version, bumped by release-please                 |
| `description`        | `<domain> — <tagline>`                                        |
| `hermes_requires`    | `">=1.0.0"`                                                   |
| `distribution_owned` | `SOUL.md` and `distribution.yaml` only                        |

Because `config.yaml` and `.env` are not owned by the distribution,
`hermes profile update` never resets an agent's model, keys or Telegram bot.

The installer compares the domain in an installed agent's `distribution.yaml`
with the repository's, and skips the agent when they differ.

## What the installer writes into `profile.yaml`

Only when the agent's `profile.yaml` has no `ui_meta` yet:

```yaml
ui_meta:
  hermes-bots:
    title: "Athéna"                                   # README name
    description: "Goddess of wisdom. Turns what you learn into what you share."  # README tagline
    color: "#8fb0c8"                                   # README color
```

After that, the Agents view owns this block: what you change there stays.
