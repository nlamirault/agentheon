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

| Step | Command or file                                                    | When                                                                     |
| ---- | ------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| 0    | skip the agent                                                     | it exists with another domain, or was not installed from this repository |
| 1    | `hermes profile create <slug>`                                     | the agent does not exist                                                 |
| 2    | `hermes profile install agents/<slug> --name <slug> --force --yes` | always                                                                   |
| 3    | `hermes profile describe <slug> --text "<domain> — <tagline>"`     | always                                                                   |
| 4    | append `ui_meta.hermes-bots` to `profiles/<slug>/profile.yaml`     | the file has no `ui_meta` yet                                            |

An agent exists when its profile directory holds one of `config.yaml`, `.env`,
`SOUL.md`, `profile.yaml`, `auth.json` or `state.db`. The script skips an
existing agent when its profile has no `distribution.yaml` (it was not
installed from this repository; the script names the cron jobs, MCP servers and
toolset limits it finds there), or when the domain in that `distribution.yaml`
differs from the one in `agents/<slug>/README.md`. Installing over either would
keep the old memories under the new persona. The message gives the
`hermes profile export` and `hermes profile delete` commands that start it
clean.

The script never writes an agent's `.env`: Telegram bot tokens go there by hand.

Exit status: `0` when every agent is installed; `1` when one was skipped. Without
`--dry-run`, the script stops before any change when `hermes` is missing or
older than 1.0.0.

## `hack/validate-agents.sh`

Checks every `agents/<slug>/`, reports every error, and exits `1` if there is any. CI
and the pre-commit hook run it.

| Check                                                                                                            |
| ---------------------------------------------------------------------------------------------------------------- |
| The slug is lowercase letters, digits and dashes.                                                                |
| `README.md`, `SOUL.md`, `distribution.yaml` and `avatar.svg` exist.                                              |
| The frontmatter has every required key; `color` is `#rrggbb`; `order` is a number.                               |
| `distribution.yaml` has `name: <slug>`, a semver `version` and `hermes_requires: ">=1.0.0"`.                     |
| `SOUL.md` starts with `# <name> — <domain>` and ends with a boundaries section identical to every other agent's. |
