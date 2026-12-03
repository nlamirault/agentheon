<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Scripts Reference

> **Reference** — factual and comprehensive. The canonical source is each
> script's own header comment (`./<script> --help` or `help`). This page
> documents the three operator-facing entry points: `agentheon.sh`,
> `hack/set-model.sh`, and `hack/gateway.sh`, the generator of the canonical
> Agent Plugin, `hack/gen-plugin.sh`, and the generator of its per-runtime
> files, `hack/gen-manifests.sh`.

Agentheon derives every Hermes profile from a single source of truth —
`agents/<slug>/README.md` frontmatter. The three operator scripts read that
source and act on a Hermes home (`$HERMES_HOME`, default `~/.hermes`). All
three are pure Bash, `set -euo pipefail`, colourised (auto-off when stdout is
not a TTY or `NO_COLOR=1`), and expose their header comment via `--help` /
`help`. `hack/gen-plugin.sh` and `hack/gen-manifests.sh` read the same source
and write into the repository instead.

## `agentheon.sh` — install the pantheon

Installs the whole pantheon into a Hermes Agent home. For every
`agents/*/README.md` it writes a profile under `$HERMES_HOME/profiles/<slug>/`,
seeds shared team context, and rebuilds the routing matrix Zeus uses to dispatch
work. Meant to run on the VPS that hosts Hermes Agent.

### Usage

```bash
./agentheon.sh [install] [--cli|--no-cli] [--dry-run] [--home DIR] \
               --secrets bitwarden --bws-project-id UUID
./agentheon.sh --help
```

A secret source is **required** — the script refuses to run without one.

### What it writes per profile

| File           | Purpose                                                                                                                                         | Regenerated                                  |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------- |
| `config.yaml`  | The file Hermes reads: `model` (provider/model/reasoning/base_url), `toolsets`, `skills`, `memory`, and the optional `secrets.bitwarden` block. | Every run                                    |
| `profile.yaml` | Portable descriptor (description + required skills) for review/portability. Hermes ignores it.                                                  | Every run                                    |
| `SOUL.md`      | Identity only — who the agent is, how it speaks, what it avoids. Persona frontmatter is rendered to prose voice.                                | Managed block; hand edits outside it survive |
| `AGENTS.md`    | Project operating guide — scope, handoff routes, shared-context pointers, skills, finalization gate, agent body.                                | Managed block; hand edits outside it survive |

It also installs each agent's vendored skills
(`agents/<slug>/skills/*`) into that profile's own skill store
(`$HERMES_HOME/profiles/<slug>/skills/agentheon/`), installs its scheduled tasks
(`agents/<slug>/crons/*.md` → `$HERMES_HOME/crons/<name>.yaml`, see
[crons.md](crons.md)), seeds `team/*.md` into `$HERMES_HOME/team/company/`, and
writes the routing matrix to `$HERMES_HOME/team/company/routing.md`.

### Two install paths, same source

| Path             | Flag                 | hermes CLI | Behaviour                                                                                                      |
| ---------------- | -------------------- | ---------- | -------------------------------------------------------------------------------------------------------------- |
| file-drop        | `--no-cli` (default) | optional   | Writes files directly. If the CLI is present, also registers the profile so it shows in `hermes profile list`. |
| CLI (imperative) | `--cli`              | required   | Delegates to `hack/gen-hermes-profiles.sh`; sets config through `hermes config set`.                           |

Aliases (`aliases:` frontmatter) and cron registration are CLI-only; without the
CLI the file-drop path writes the spec and skips registration with a warning.

### Options

| Option                  | Description                                                                      |
| ----------------------- | -------------------------------------------------------------------------------- |
| `install`               | Install/refresh all profiles (default action).                                   |
| `--no-cli`              | File-drop only; no hermes CLI required (default).                                |
| `--cli`                 | Delegate to `hack/gen-hermes-profiles.sh` (needs the hermes CLI).                |
| `--dry-run`, `-n`       | Show what would happen; write nothing.                                           |
| `--home DIR`            | Hermes home (default `$HERMES_HOME` or `~/.hermes`).                             |
| `--secrets NAME`        | *(required)* Secret source to wire in (`bitwarden`).                             |
| `--bws-project-id UUID` | *(required with bitwarden)* Bitwarden project id; implies `--secrets bitwarden`. |
| `-h`, `--help`          | Show help.                                                                       |

### Environment overrides

Flags take precedence over env.

| Variable                      | Default                                      | Purpose                                               |
| ----------------------------- | -------------------------------------------- | ----------------------------------------------------- |
| `HERMES_HOME`                 | `~/.hermes`                                  | Profiles root parent.                                 |
| `MODEL_DEEP`                  | `agentheon.toml` (`[harness.hermes.models]`) | provider/model for agents with `model: deep`.         |
| `MODEL_STANDARD`              | `agentheon.toml` (`[harness.hermes.models]`) | provider/model for agents with `model: standard`.     |
| `MODEL_FAST`                  | `agentheon.toml` (`[harness.hermes.models]`) | provider/model for agents with `model: fast`.         |
| `MODEL_OPUS` / `MODEL_SONNET` | *(unset)*                                    | Older names for `MODEL_DEEP` / `MODEL_STANDARD`.      |
| `MODEL_BASE_URL`              | `https://openrouter.ai/api/v1`               | OpenAI-compatible endpoint (`model.base_url`).        |
| `MODEL_MAX_TOKENS`            | `32768`                                      | Per-request token ceiling (`model.max_tokens`).       |
| `MODEL_PROVIDER`              | *(unset — global override)*                  | Overrides `model.provider` for every profile.         |
| `MODEL_ID`                    | *(unset — global override)*                  | Overrides `model.model`, verbatim (slashes kept).     |
| `MODEL_DEFAULT`               | *(unset — global override)*                  | Overrides `model.default` (falls back to `MODEL_ID`). |
| `MODEL_REASONING_EFFORT`      | *(unset — global override)*                  | Overrides `model.reasoning_effort` (else per-agent).  |
| `AGENTHEON_SECRETS`           | *(unset — required)*                         | Secret source (`bitwarden`).                          |
| `BWS_PROJECT_ID`              | *(unset — required with bitwarden)*          | Bitwarden project id.                                 |
| `BWS_SERVER_URL`              | `https://vault.bitwarden.com`                | Bitwarden server URL.                                 |
| `BWS_TOKEN_ENV`               | `BWS_ACCESS_TOKEN`                           | Name of the env var holding the access token.         |

The `MODEL_PROVIDER` / `MODEL_ID` / `MODEL_DEFAULT` / `MODEL_REASONING_EFFORT` overrides
share the [`set-model.sh`](#hackset-modelsh--set-the-model-across-all-profiles) contract:
set them to flatten **every** agent to one model regardless of its `model:` tier
(e.g. `MODEL_PROVIDER=openrouter MODEL_ID=google/gemma-4-31b-it:free ./agentheon.sh …`);
leave them unset to keep the per-agent tier, resolved through `agentheon.toml`
`[harness.hermes.models]` or `MODEL_DEEP` / `MODEL_STANDARD` / `MODEL_FAST`.
`MODEL_ID` is emitted verbatim as `model.model` (its slashes are kept, unlike the
`provider/model` tier strings). Crons carry no model of their own, so re-pointing the
profiles re-points their crons too.

### Secrets

Plaintext `.env` is **never** touched (add keys with `hermes -p <name> setup`).
With `--secrets bitwarden`, a `secrets.bitwarden` block is emitted into every
`config.yaml` so provider keys resolve once from a Bitwarden project at runtime
instead of being duplicated per-profile. The access token stays in the shell
(`BWS_ACCESS_TOKEN`) — only the *name* of the env var is written, never the
token itself. See [ADR-0003](../decisions/0003-secret-management.md) and the
[secrets how-to](../how-to/manage-secrets.md).

### Make targets

| Command                | Runs                               |
| ---------------------- | ---------------------------------- |
| `make install`         | `./agentheon.sh install`           |
| `make install-dry-run` | `./agentheon.sh install --dry-run` |

## `hack/set-model.sh` — set the model across all profiles

Sets the `model:` block in `config.yaml` for **every** Hermes profile: the
`default` profile (`$HERMES_HOME/config.yaml`) and every named deity profile
(`$HERMES_HOME/profiles/<slug>/config.yaml`). It writes nested keys via
`hermes config set model.<key>` (not a raw YAML patch), so Hermes owns the
schema. Named profiles are discovered by directory, so a profile with no
`config.yaml` yet gets one created by the first `set`.

Use this to re-point every profile at a new model without re-running the full
`agentheon.sh install` — but note `install` overwrites `config.yaml` from
frontmatter, so a model set here is transient until you fold it into the source.

### Usage

```bash
hack/set-model.sh                 # apply to default + all named profiles
hack/set-model.sh --dry-run       # print what would change, touch nothing
hack/set-model.sh -p zeus         # apply to ONE named profile only
hack/set-model.sh --default-only  # apply to the default profile only
hack/set-model.sh help
```

Requires the `hermes` CLI on `PATH`.

### The model block written

```yaml
model:
  provider: openrouter
  model: meta/muse-spark-1.3
  reasoning_effort: high
  default: meta/muse-spark-1.3
  base_url: https://openrouter.ai/api/v1
  max_tokens: 32768
```

### Environment overrides

| Variable                 | Default                          |
| ------------------------ | -------------------------------- |
| `MODEL_PROVIDER`         | `openrouter`                     |
| `MODEL_ID`               | `meta/muse-spark-1.3`            |
| `MODEL_REASONING_EFFORT` | `high`                           |
| `MODEL_DEFAULT`          | `meta/muse-spark-1.3`            |
| `MODEL_BASE_URL`         | `https://openrouter.ai/api/v1`   |
| `MODEL_MAX_TOKENS`       | `32768`                          |
| `HERMES_HOME`            | `~/.hermes`                      |
| `NO_COLOR=1`             | disable ANSI colour              |

## `hack/gateway.sh` — manage the multiplex cron gateway

Manages the **single** Hermes messaging gateway that serves every deity. A
gateway is the process that fires a profile's cron jobs and delivers their
output. Rather than one gateway per cron-owning deity, Agentheon runs **one**
gateway on the `default` profile as a *multiplexer*: it ticks and serves every
named profile at once. See
[ADR-0005](../decisions/0005-multiplex-cron-gateway.md).

Each deity is a satellite profile (`gateway.enabled=false`, pinned by
`gen-hermes-profiles.sh`) that shares the default gateway's listener. Hermes
refuses a second per-profile gateway while the multiplexer serves it, so the
default gateway is the only one this script manages.

### Usage

```bash
hack/gateway.sh install       # configure default as multiplexer + install the gateway
hack/gateway.sh list          # list all profiles and gateway status
hack/gateway.sh start         # start the default multiplex gateway
hack/gateway.sh stop          # stop it
hack/gateway.sh restart       # restart it
hack/gateway.sh status        # show its status
hack/gateway.sh help
```

Extra `hermes` flags pass through, e.g.:

```bash
hack/gateway.sh install --start-now
hack/gateway.sh install --force
hack/gateway.sh start --system
```

Requires the `hermes` CLI on `PATH`.

### What `install` does

1. Writes `BWS_ACCESS_TOKEN` (if set) into the default profile's `.env`
   (`$HERMES_HOME/.env`) at mode `600`, preserving other keys. No-op when unset.
2. Sets `gateway.enabled=true` and `gateway.multiplex_profiles=true` on the
   default profile — the other side of the satellites' pinned
   `gateway.enabled=false`.
3. Reports the cron-owning deities the multiplexer will fire (derived from
   `agents/<slug>/crons/*.md`).
4. Runs `hermes gateway install` (with any pass-through flags).

The multiplexer serves **all** named profiles (no allowlist); a profile with no
crons simply has nothing to fire. To restrict it, set
`gateway.multiplex_profile_allowlist` in the default `config.yaml` by hand — it
is a YAML list, which `hermes config set` cannot write.

### Environment

| Variable           | Default     | Purpose                                                              |
| ------------------ | ----------- | -------------------------------------------------------------------- |
| `HERMES_HOME`      | `~/.hermes` | Profiles root parent.                                                |
| `BWS_ACCESS_TOKEN` | *(unset)*   | Bitwarden bootstrap token, written to the default `.env` on install. |
| `NO_COLOR=1`       | —           | Disable ANSI colour.                                                 |

## `hack/gen-plugin.sh` — generate the canonical Agent Plugin

Generates `plugins/agentheon/`, the harness-neutral package of the pantheon
(ADR-0007): an [Agent Plugins](https://agent-plugins.org/) 1.0.0
`plugin.json` and `mcp.json`, one Claude Code agent file per deity, and every
vendored skill once. The output is committed; see [Canonical Agent Plugin](plugin.md) for its
format.

### Usage

```bash
hack/gen-plugin.sh            # regenerate plugins/agentheon/
hack/gen-plugin.sh --check    # fail if plugins/agentheon/ differs from a fresh render
hack/gen-plugin.sh --help
```

It needs Bash 4.4 or later, `git` and `shasum`, and no harness CLI. It reads
`agents/*/README.md`, `agents/*/skills/`, `agentheon.toml`
(`[harness.claude.models]`, `[harness.claude.capabilities]`) and
`team/baseline-contract.md`. The prompt text comes from the helpers the Hermes
generators use (`soul_block`, `operating_guide` and `baseline_contract` in
`hack/lib-frontmatter.sh`).

### What it writes

| Path                                 | Content                                                                                    |
| ------------------------------------ | ------------------------------------------------------------------------------------------ |
| `plugins/agentheon/plugin.json`      | Agent Plugins 1.0.0 manifest.                                                              |
| `plugins/agentheon/mcp.json`         | Agent Plugins 1.0.0 MCP configuration: the `agentheon` server, `agentheon-bridge serve`.   |
| `plugins/agentheon/agents/<slug>.md` | Frontmatter (`name`, `description`, `model`, `tools`, `skills`) and the rendered prompt.   |
| `plugins/agentheon/skills/<name>/`   | Copy of `agents/<slug>/skills/<name>/`, once per skill name.                               |

A run replaces the whole `plugins/agentheon/` directory, so a deleted agent or
skill disappears from the plugin too. The paths that
[`hack/gen-manifests.sh`](#hackgen-manifestssh--generate-the-per-runtime-manifests-and-persona-adapters)
owns there (`manifest_plugin_paths` in `hack/lib-frontmatter.sh`) are kept on
a rewrite and skipped by `--check`.

### When it fails

- Two deities vendor different content under one skill name.
- A `SKILL.md` `name:` differs from its directory name.
- A rendered agent lacks the baseline contract, verbatim.
- A deity has the `delegate` capability but no `handoffs` (it would get a bare
  `Agent` tool).
- `agentheon.toml` has no Claude model for a deity's model tier.
- With `--check`: any difference with the committed `plugins/agentheon/` (a
  changed, extra or missing file, or an executable bit).

### Make targets

| Command             | Runs                                                   |
| ------------------- | ------------------------------------------------------ |
| `make plugin`       | `./hack/gen-plugin.sh`, then `./hack/gen-manifests.sh` |
| `make plugin-check` | `./hack/gen-plugin.sh --check`, in `make agents-check` |

The `Agents` workflow and the `agents-plugin` pre-commit hook run the same
check.

## `hack/gen-manifests.sh` — generate the per-runtime manifests and persona adapters

Generates what each harness needs beside the canonical plugin (ADR-0007,
[#95](https://github.com/nlamirault/agentheon/issues/95)): the marketplace
files at the repository root, the Claude Code manifest, and a persona per
deity for Codex, GitHub Copilot, Grok Build and OpenCode. The output is
committed; see [Per-runtime files](plugin.md#per-runtime-files) for each format.

### Usage

```bash
hack/gen-manifests.sh            # regenerate the per-runtime files
hack/gen-manifests.sh --check    # fail if they differ from a fresh render
hack/gen-manifests.sh --help
```

It needs Bash 4.4 or later and no harness CLI. It reads
`plugins/agentheon/plugin.json` (run `make plugin` first), `agents/*/README.md`,
`agentheon.toml` (root `plugin`, and per harness `eligible_tiers`, `persona`,
`[.models]` and `[.capabilities]`) and `team/baseline-contract.md`. The prompt
is the one `hack/gen-plugin.sh` renders (`agent_prompt` in
`hack/lib-frontmatter.sh`).

### What it writes

| Path                                                          | Content                                                                 |
| ------------------------------------------------------------- | ----------------------------------------------------------------------- |
| `.claude-plugin/marketplace.json`                             | Claude Code marketplace; Codex, Copilot and Grok read it as a fallback. |
| `.agents/plugins/marketplace.json`                            | Codex marketplace.                                                      |
| `.github/plugin/marketplace.json`                             | GitHub Copilot CLI marketplace.                                         |
| `.grok-plugin/marketplace.json`                               | Grok Build marketplace.                                                 |
| `plugins/agentheon/.claude-plugin/plugin.json`                | Claude Code plugin manifest.                                            |
| `plugins/agentheon/com.github.copilot/agents/<slug>.agent.md` | Copilot custom agent, specialists only.                                 |
| `plugins/agentheon/codex/<slug>.md`                           | Codex persona (`model_instructions_file`), specialists only.            |
| `plugins/agentheon/grok/<slug>.md`                            | Grok persona (`grok --agent <file>`), specialists only.                 |
| `plugins/agentheon/opencode/`                                 | OpenCode config dir: `opencode.json`, `agents/<slug>.md`, `skills`.     |

A run replaces each of these paths, so a deleted deity loses its personas too.
A persona path comes from `persona` in `agentheon.toml`; a deity gets one only
when the harness may host its tier (`eligible_tiers`).

### When it fails

- `agentheon.toml` has no root `plugin`, or a harness this script renders has
  no `persona` under one of the paths it owns, or a `persona` without `{slug}`.
- `plugins/agentheon/plugin.json` is missing or unreadable, or names another
  plugin than `agentheon.toml`.
- A prompt lacks the baseline contract, verbatim.
- An OpenCode deity has the `delegate` capability but no `handoffs`.
- With `--check`: any difference with the committed files (a changed, extra or
  missing file, a changed `opencode/skills` link, or an executable bit).

A harness with no model for a deity's tier is a warning: the persona leaves
`model` out and the harness default applies.

### Make targets

| Command                | Runs                                                      |
| ---------------------- | --------------------------------------------------------- |
| `make manifests`       | `./hack/gen-manifests.sh`                                 |
| `make manifests-check` | `./hack/gen-manifests.sh --check`, in `make agents-check` |

The `Agents` workflow (`Manifests in sync`) and the `agents-manifests`
pre-commit hook run the same check.

## See also

- [Canonical Agent Plugin](plugin.md) — the generated package, its per-runtime
  files and their formats.
- [Smoke-test the plugin in each harness](../how-to/smoke-test-each-harness.md)
  — install and launch checks per harness.
- [Cron catalog and schedule schema](crons.md) — what the gateway fires.
- [Agent catalog and profile schema](agents.md) — the frontmatter these scripts read.
- [Install the pantheon](../how-to/install-the-pantheon.md) — task-oriented walkthrough.
- Other `hack/` helpers (`gen-hermes-profiles.sh`, `gen-crons.sh`,
  `validate-agents.sh`, `validate-crons.sh`, …) are internal generators/linters,
  wired into the `Makefile`; run `make help` to list them.
