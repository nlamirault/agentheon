<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Add a new agent to the pantheon

This guide adds a sixth agent, for example **Hestia** for DevOps and
infrastructure. An agent is one directory under `agents/`.

## 1. Create the directory

```bash
mkdir agents/hestia
cp agents/athena/avatar.svg agents/hestia/avatar.svg
```

Change the color in `avatar.svg` to the agent's accent.

## 2. Write the card: `README.md`

The website and the installer read its frontmatter. Every key below is required
except `tone`, `handoffs`, `does` and `does_not`.

```markdown
---
name: Hestia
title: The Keeper
domain: DevOps & Infrastructure
emoji: "🔥"
color: "#d9822b"
tagline: Keeper of the hearth. Keeps the pipelines burning.
order: 6
tone: Calm and careful; reversible changes first.
handoffs:
  - argus
does:
  - Manage CI/CD, infrastructure as code, and deployments.
does_not:
  - Deploy to production without confirmation.
---

Hestia keeps the build, the infrastructure and the deployments running.
```

## 3. Write the persona: `SOUL.md`

The first line is `# <name> — <domain>`. Copy the structure of an existing
specialist: who the agent is, how it works, its deliverable, and how it works
with the team. End the file with the **Non-Negotiable Boundaries** section,
copied verbatim from another agent's `SOUL.md`.

## 4. Write the manifest: `distribution.yaml`

```yaml
name: hestia
version: 1.0.0 # x-release-please-version
description: "DevOps & Infrastructure — Keeper of the hearth. Keeps the pipelines burning."
hermes_requires: ">=1.0.0"
author: "Nicolas Lamirault"
license: "Apache-2.0"
distribution_owned:
  - SOUL.md
  - distribution.yaml
```

Add the file to `extra-files` in `.github/release-please-config.json`, so its
version follows the releases.

## 5. Tell Zeus

Add the agent to the team table in `agents/zeus/SOUL.md`, and to Zeus'
`handoffs` in `agents/zeus/README.md`. Zeus only routes to the agents its
persona names.

## 6. Validate and install

```bash
make agents-validate
make install AGENT=hestia
make update            # pushes Zeus' new SOUL.md
```

The new agent appears in the Agents view.
