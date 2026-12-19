<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Install the pantheon into Hermes Agent

This guide installs, updates and removes the Agentheon agents on a Hermes Agent
host. Run every command on that host, from a clone of this repository.

> Prerequisites: Hermes Agent **1.0.0 or later** on the host, with a working
> model in the default agent.

## Install every agent

```bash
make install
```

For each `agents/<slug>/`, `hack/install.sh`:

1. skips the agent, and says how to start it clean, when an agent of that name
   exists but was not installed from Agentheon or was installed for another
   domain (see [Upgrade from the five role agents](#upgrade-from-the-five-role-agents));
2. creates the agent with `hermes profile create <slug>` if it does not exist,
   which copies the current agent's model and provider keys, without bot tokens
   or allowlists, and shares its logins;
3. installs the distribution over it with `hermes profile install
   agents/<slug> --force --yes`, which writes `SOUL.md` and records this
   directory as the source;
4. sets the role other agents read with `hermes profile describe`;
5. writes the Agents view metadata (title, description, color) into the agent's
   `profile.yaml`, once.

Preview it first with `make install-dry-run`. The script exits `1` when it
skipped an agent.

Then give each agent its Telegram bot: see
[Set up one Telegram bot per agent](set-up-telegram-bots.md).

## Install one agent

```bash
make install AGENT=hestia
```

## Update the agents after a pull

```bash
git pull
make update
```

`make update` runs `hermes profile update <slug>` for each agent. It refreshes
`SOUL.md` from this checkout and leaves the agent's model, keys, Telegram bot,
memories and sessions alone. `make install` does the same and also picks up new
agents.

Do not use `make update` when an agent's domain changed: it would keep the old
memories under the new persona. Start that agent clean instead, as below.

## Upgrade from the five role agents

[ADR-0009](../decisions/0009-life-domain-agents.md) replaced Zeus, Athena,
Hephaestus, Artemis and Argus with seven life-domain agents:

- **Zeus and Athena changed domain.** Zeus went from routing to open source
  maintenance, Athena from architecture to knowledge and career.
- **Hestia and Iris reuse old slugs.** An Agentheon older than ADR-0008 had a
  DevOps Hestia and a community Iris.
- **Hephaestus, Artemis and Argus are gone.**

`hermes profile update` and a reinstall both keep an agent's memories and
sessions, so the old memories would leak into the new persona. Back up and
delete each of those agents, then install again:

```bash
hermes profile list
for agent in zeus athena hestia iris hephaestus artemis argus; do
  hermes profile export "$agent"
  hermes profile delete "$agent"
done
make install
```

Skip the names `hermes profile list` does not show. `hermes profile export`
packs the agent into `~/.hermes/profile-exports/`: that archive is your copy,
because `hermes profile delete` removes the agent's memories, sessions and
`.env`, Telegram bot token included. `hermes profile delete` asks you to type
the agent's name; add `--yes` to skip that.

The installer protects you if you forget: it skips an agent installed for
another domain, or not installed from Agentheon, and prints the two commands:

```text
🟠 zeus: this agent was installed for another domain (Routing & Coordination, now Open Source Maintenance).
   Installing over it would keep its memories and sessions under the new persona,
   so it is skipped. Back it up and delete it, then run the installer again:
   hermes profile export zeus && hermes profile delete zeus
```

This guide covers the memory Hermes keeps in the agent's home. If an agent uses
an external memory provider (`memory.provider` in its `config.yaml`), check
that provider's documentation for what deleting the agent removes: this guide
does not verify it.

## Install from another Hermes home

The installer reads profiles under `~/.hermes`. If the host keeps Hermes
elsewhere, point it there:

```bash
HERMES_ROOT=/srv/hermes make install
```

Use `HERMES_BIN` if the `hermes` command is not on your `PATH`.

## Remove other agents

Agents from an earlier Agentheon, or made by hand, show up in the Agents view
too. List them:

```bash
hermes profile list
```

Delete one only once you are sure you no longer need its memories and sessions:

```bash
hermes profile export <name>
hermes profile delete <name>
```

## Troubleshooting

- **The installer skipped an agent.** It exists with another domain or was not
  installed from Agentheon. Export and delete it as the installer says, then
  run `make install` again.
- **An agent is missing from the Agents view.** Run `hermes gateway status`: the
  multiplexing gateway serves new agents on its own. If the agent shows as
  parked, run `hermes -p <slug> gateway start`.
- **An agent answers with the wrong model or no key.** It was created before the
  default agent had one. Run `hermes -p <slug> setup`.
- **Iris cannot reach the other agents.** `message_agent` exists only in an
  agent's Bot Chat. Open Iris from the Agents view rather than from Telegram or
  `hermes -p iris chat`.
- **Your title or color edit from the Agents view came back.** It does not: the
  installer writes that metadata only when `profile.yaml` has none.
