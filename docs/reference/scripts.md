<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Scripts and make targets

## Make targets

| Target                  | What it does                                                         |
| ----------------------- | -------------------------------------------------------------------- |
| `make agents-validate`  | Runs `hack/validate-agents.sh`.                                      |
| `make install`          | Runs `hack/install.sh`. `AGENT=<slug>` installs one agent.           |
| `make install-dry-run`  | Runs `hack/install.sh --dry-run`.                                    |
| `make update`           | Runs `hermes profile update <slug> --yes` for every agent.           |
| `make web-*`            | Builds, serves and deploys the website (`web/`).                     |

## `hack/install.sh`

Installs the agents into the Hermes Agent host it runs on.

```text
hack/install.sh [--dry-run] [<slug>...]
```

| Argument / variable | Default     | Meaning                                                   |
| ------------------- | ----------- | --------------------------------------------------------- |
| `<slug>...`         | every agent | Agents to install, by directory name under `agents/`.     |
| `--dry-run`         | off         | Print the commands and the metadata; change nothing.      |
| `HERMES_BIN`        | `hermes`    | The Hermes command.                                       |
| `HERMES_ROOT`       | `~/.hermes` | The Hermes root home, the one that holds `profiles/`.     |

For each agent, in order:

| Step | Command or file                                                    | When                                  |
| ---- | ------------------------------------------------------------------ | ------------------------------------- |
| 1    | `hermes profile create <slug>`                                     | the agent does not exist              |
| 2    | `hermes profile install agents/<slug> --name <slug> --force --yes` | always                                |
| 3    | `hermes profile describe <slug> --text "<domain> — <tagline>"`     | always                                |
| 4    | append `ui_meta.hermes-bots` to `profiles/<slug>/profile.yaml`     | the file has no `ui_meta` yet         |

When an agent exists but has no `distribution.yaml` in its profile (it was not
installed from this repository), the script warns, names the cron jobs, MCP
servers and toolset limits it finds there, and replaces only `SOUL.md`.

Exit status: `0` on success. Without `--dry-run`, the script stops before any
change when `hermes` is missing or older than 1.0.0.

## `hack/validate-agents.sh`

Checks every `agents/<slug>/`, reports every error, and exits `1` if there is any. CI
and the pre-commit hook run it.

| Check                                                                  |
| ---------------------------------------------------------------------- |
| The slug is lowercase letters, digits and dashes.                      |
| `README.md`, `SOUL.md`, `distribution.yaml` and `avatar.svg` exist.    |
| The frontmatter has every required key; `color` is `#rrggbb`; `order` is a number. |
| Every `handoffs` entry names another existing agent.                   |
| `distribution.yaml` has `name: <slug>`, a semver `version` and `hermes_requires: ">=1.0.0"`. |
| `SOUL.md` starts with `# <name> — ` and ends with a boundaries section identical to every other agent's. |
