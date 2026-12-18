<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Agent catalog and file reference

## Catalog

| Agent                                         | Domain                  | Gate                | Hands off to          |
| --------------------------------------------- | ----------------------- | ------------------- | --------------------- |
| ⚡ [Zeus](../../agents/zeus/README.md)         | Routing & Coordination  | —                   | all four specialists  |
| 🦉 [Athena](../../agents/athena/README.md)     | Architecture & Planning | plan                | Hephaestus            |
| 🔨 [Hephaestus](../../agents/hephaestus/README.md) | Implementation      | build               | Artemis               |
| 🏹 [Artemis](../../agents/artemis/README.md)   | Testing & QA            | test: PASS or FAIL  | Argus, Hephaestus     |
| 👁 [Argus](../../agents/argus/README.md)       | Security & Review       | review: PASS or FAIL | Hephaestus           |

## Agent directory

Each agent is a directory `agents/<slug>/`. The slug is the Hermes agent
(profile) name: lowercase letters, digits and dashes.

| File                | Read by                                   | Installed into the Hermes agent |
| ------------------- | ----------------------------------------- | ------------------------------- |
| `README.md`         | the website, `hack/install.sh`            | no                              |
| `SOUL.md`           | Hermes (the agent's system prompt)        | yes, owned by the distribution  |
| `distribution.yaml` | `hermes profile install` / `update`       | yes, owned by the distribution  |
| `avatar.svg`        | the website                               | no                              |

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
| `handoffs` | no       | Agents this one passes work to. Each must exist under `agents/`.         |
| `does`     | no       | Website.                                                                 |
| `does_not` | no       | Website.                                                                 |

## `SOUL.md`

- The first line is `# <name> — <domain>`.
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

Because `config.yaml` is not owned by the distribution, `hermes profile update`
never resets an agent's model or provider.

## What the installer writes into `profile.yaml`

Only when the agent's `profile.yaml` has no `ui_meta` yet:

```yaml
ui_meta:
  hermes-bots:
    title: "Athena"                                   # README name
    description: "Goddess of wisdom. Designs before a line is written."  # README tagline
    color: "#8fb0c8"                                   # README color
```

After that, the Agents view owns this block: what you change there stays.
