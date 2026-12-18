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

1. creates the agent with `hermes profile create <slug>` if it does not exist,
   which copies the current agent's model and provider keys and shares its
   logins;
2. installs the distribution over it with `hermes profile install
   agents/<slug> --force --yes`, which writes `SOUL.md` and records this
   directory as the source;
3. sets the role other agents read with `hermes profile describe`;
4. writes the Agents view metadata (title, description, color) into the agent's
   `profile.yaml`, once.

Preview it first with `make install-dry-run`.

## Install one agent

```bash
make install AGENT=athena
```

## Update the agents after a pull

```bash
git pull
make update
```

`make update` runs `hermes profile update <slug>` for each agent. It refreshes
`SOUL.md` from this checkout and leaves the agent's model, keys, memories and
sessions alone. `make install` does the same and also picks up new agents.

## Install from another Hermes home

The installer reads profiles under `~/.hermes`. If the host keeps Hermes
elsewhere, point it there:

```bash
HERMES_ROOT=/srv/hermes make install
```

Use `HERMES_BIN` if the `hermes` command is not on your `PATH`.

## Upgrade a host that ran an earlier Agentheon

The earlier Agentheon wrote its own profiles, with generated `config.yaml`,
vendored skills, cron jobs and toolset limits. When an agent of the same name
exists and was not installed from this repository, the installer replaces only
its `SOUL.md` and warns:

```text
🟠 argus: this agent was not installed from Agentheon. Only its SOUL.md is replaced;
   its config.yaml, skills, cron jobs and MCP servers stay as they are.
   Found: cron jobs (cron/jobs.json), MCP servers (mcp.json).
```

To start those agents clean, back them up, delete them, and install again:

```bash
for agent in zeus athena hephaestus artemis argus; do
  hermes profile export "$agent"
  hermes profile delete "$agent"
done
make install
```

`hermes profile delete` removes the agent's memories and sessions: the export in
`~/.hermes/profile-exports/` is your copy.

## Remove the old deities

The other deities of an earlier Agentheon show up in the Agents view too. List
them:

```bash
hermes profile list
```

Delete one only once you are sure you no longer need its memories and sessions:

```bash
hermes profile export <name>
hermes profile delete <name>
```

## Troubleshooting

- **An agent is missing from the Agents view.** Run `hermes gateway status`: the
  multiplexing gateway serves new agents on its own. If the agent shows as
  parked, run `hermes -p <slug> gateway start`.
- **An agent answers with the wrong model or no key.** It was created before the
  default agent had one. Run `hermes -p <slug> setup`.
- **Zeus cannot message its teammates.** `message_agent` exists only in an
  agent's Bot Chat. Open Zeus from the Agents view rather than with
  `hermes -p zeus chat`.
- **Your title or color edit from the Agents view came back.** It does not: the
  installer writes that metadata only when `profile.yaml` has none.
