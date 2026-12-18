<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Run your first task through the pantheon

In this tutorial you install the five Agentheon agents on a Hermes Agent host,
find them in the Agents view, and send Zeus a small task that goes through the
plan, build, test and review gates.

You need a host running **Hermes Agent 1.0.0 or later**, with a working model:
`hermes chat` answers you. The Desktop app or the Webapp must be connected to
that host.

## 1. Get the agents

On the Hermes host, clone the repository:

```bash
git clone https://github.com/nlamirault/agentheon
cd agentheon
```

Look at what you are about to install:

```bash
make install-dry-run
```

Each agent prints the `hermes` commands it would run, and the Agents view
metadata it would write.

## 2. Install them

```bash
make install
```

The installer checks your Hermes version, then creates and installs Zeus,
Athena, Hephaestus, Artemis and Argus. It ends with:

```text
🟢 Installed: argus artemis athena hephaestus zeus
```

Check them from the CLI:

```bash
hermes profile list
```

Each agent is listed with its distribution, for example `zeus@1.0.0`.

## 3. Find them in the Agents view

Open the Desktop app or the Webapp. The **Agents** section of the left sidebar
lists the five agents, each with its title and its color. Click **Zeus**: its
Bot Chat opens.

## 4. Send Zeus a task

In Zeus' Bot Chat, ask for a small change in a repository the host can reach:

```text
In ~/src/demo, add a --version flag to the CLI that prints the version from
pyproject.toml.
```

Zeus does not write the code. Watch it route:

1. It messages **Athena**, who returns a plan.
2. It hands the plan to **Hephaestus**, who builds it and shows the run output.
3. It asks **Artemis** for tests and a PASS or FAIL verdict.
4. It asks **Argus** for a review and a verdict.

Each teammate's reply arrives back in Zeus' chat. You can also open any agent's
own chat to see its side of the exchange.

## 5. Read the synthesis

Zeus ends with one answer: what changed, the evidence from each gate, and what
is left. If a gate failed twice, Zeus stops and tells you why instead of looping.

## What you learned

- Each Agentheon agent is a Hermes agent (a profile), installed from
  `agents/<slug>/`.
- The Agents view shows them because the installer writes their title,
  description and color into each `profile.yaml`.
- Zeus routes with `message_agent`, and the specialists answer with verdicts.

Next: [add a new agent](../how-to/add-a-new-agent.md), or read how the
[pantheon works](../explanation/architecture.md).
