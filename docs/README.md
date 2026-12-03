<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Agentheon Documentation

Welcome to the Agentheon documentation. Agentheon is a pantheon of
Greek-deity software-engineering agents — Zeus orchestrates, specialists do
the work and hand off to each other along defined routes through quality gates.

Content is organized following the [Diátaxis framework](https://diataxis.fr/),
which structures documentation by user need.

## Where to Start

| I want to...                        | Go to                            |
| ----------------------------------- | -------------------------------- |
| Learn Agentheon from scratch        | [Tutorials](tutorials/)          |
| Accomplish a specific task          | [How-to Guides](how-to/)         |
| Look up an agent or convention      | [Reference](reference/)          |
| Understand how the pantheon works   | [Explanation](explanation/)      |

## Tutorials

Step-by-step lessons for learning Agentheon.

- [Run your first task through the pantheon](tutorials/getting-started.md) ← start here

## How-to Guides

Task-oriented guides for specific goals.

- [Install the pantheon into Hermes Agent](how-to/install-the-pantheon.md)
- [Add a new agent to the pantheon](how-to/add-a-new-agent.md)
- [Manage provider API keys with Bitwarden](how-to/manage-secrets.md)
- [Connect a knowledge vault (Obsidian, or any Markdown editor)](how-to/connect-a-knowledge-vault.md)
- [Smoke-test the plugin in each harness](how-to/smoke-test-each-harness.md)
- [Start the pantheon from Herdr](how-to/start-the-pantheon-from-herdr.md)

## Reference

Complete technical specifications: agent profiles, routing, conventions.

- [Agent catalog and profile schema](reference/agents.md)
- [Scripts reference: agentheon.sh, launch.sh, set-model.sh, gateway.sh, gen-plugin.sh](reference/scripts.md)
- [Canonical Agent Plugin: plugins/agentheon/](reference/plugin.md)

## Explanation

Concepts, architecture, and design decisions.

- [Pantheon architecture: orchestration, handoffs, and gates](explanation/architecture.md)

---

*Documentation structured with [Diátaxis](https://diataxis.fr/)*
