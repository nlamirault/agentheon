<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Meet the pantheon

In this tutorial you install the seven Agentheon agents on a Hermes Agent host,
find them in the Agents view, give Zeus a small open source task, tell Hestia
about your week, and ask Iris for your first morning briefing.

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
Hestia, Ploutos, Asclépios, Apollon, Athéna and Iris. It ends with:

```text
🟢 Installed: apollon asclepios athena hestia iris ploutos zeus
```

If it skipped an agent instead, a host already had an agent of that name: follow
[Upgrade from the five role agents](../how-to/install-the-pantheon.md#upgrade-from-the-five-role-agents),
then run `make install` again.

Check them from the CLI:

```bash
hermes profile list
```

Each agent is listed with its distribution, for example `zeus@1.0.0`.

## 3. Find them in the Agents view

Open the Desktop app or the Webapp. The **Agents** section of the left sidebar
lists the seven agents, each with its title and its color.

## 4. Give Zeus a task

Click **Zeus**: its Bot Chat opens. Ask for a small change in a repository the
host can reach:

```text
In ~/src/demo, add a --version flag to the CLI that prints the version from
pyproject.toml.
```

Zeus does the whole change himself: a short plan, the code, the tests, and a
review of his own diff. He ends with what changed, the build and test output
that proves it, his review findings, and anything left undone. He works on a
branch and asks before he pushes.

## 5. Tell Hestia about your week

Click **Hestia** and tell her one fact about your week, for example:

```text
The school is closed next Friday.
```

Hestia keeps it in her own memory. Ask Zeus about the school: he knows nothing
about it. Each agent remembers only its own domain.

## 6. Ask Iris for your briefing

Click **Iris** and ask:

```text
What's my briefing for today?
```

Iris sends one message to the six other agents and tells you the briefing is on
its way. When their answers arrive, she writes one short briefing: today, this
week, what needs a decision, and which agents did not answer. The school
closure shows up under this week if Hestia chose to share it.

Open Hestia's chat: you see Iris' question and Hestia's answer there.

## What you learned

- Each Agentheon agent is a Hermes agent (a profile), installed from
  `agents/<slug>/`, with its own memory.
- The Agents view shows them because the installer writes their title,
  description and color into each `profile.yaml`.
- No agent routes work to another. Iris only asks, and each agent decides what
  to share with her.

Next: [give each agent its Telegram bot](../how-to/set-up-telegram-bots.md),
or read how the [pantheon works](../explanation/architecture.md).
