<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Scripts Reference

> **Reference** — factual and comprehensive. The canonical source is each
> script's own header comment (`./<script> --help` or `help`). This page
> documents the operator-facing entry points: `agentheon.sh`,
> `hack/launch.sh`, `hack/set-model.sh` and `hack/gateway.sh`, the generator
> of the canonical Agent Plugin, `hack/gen-plugin.sh`, and the generator of
> its per-runtime files, `hack/gen-manifests.sh`.

Agentheon derives every Hermes profile from a single source of truth —
`agents/<slug>/README.md` frontmatter. `agentheon.sh`, `hack/set-model.sh` and
`hack/gateway.sh` read that source and act on a Hermes home (`$HERMES_HOME`,
default `~/.hermes`). All three are pure Bash, `set -euo pipefail`, colourised
(auto-off when stdout is not a TTY or `NO_COLOR=1`), and expose their header
comment via `--help` / `help`. `hack/launch.sh` reads the same source to start
a deity in a Herdr App space, and `hack/gen-plugin.sh` and
`hack/gen-manifests.sh` read it to write into the repository.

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

`./agentheon.sh up ...` and `./agentheon.sh task ...` hand over to
[`hack/launch.sh`](#hacklaunchsh--start-a-deity-from-herdr) before any install
option is read: they need no secrets and touch no Hermes home, and `install`
runs as before.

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

## `hack/launch.sh` — start a deity from Herdr

Starts Zeus, or a deity you name, in a [Herdr](https://herdr.dev) App space, in
the harness you choose (ADR-0007,
[#97](https://github.com/nlamirault/agentheon/issues/97)). The steps are in
[Start the pantheon from Herdr](../how-to/start-the-pantheon-from-herdr.md).
It lives beside the installer rather than inside it: `agentheon.sh` requires a
secret source on every run and acts on a Hermes home, while a launch needs
neither, so `agentheon.sh` hands `up` and `task` to this script before it reads
any option.

### Usage

```bash
hack/launch.sh up   [--harness H] [--dir DIR] [OPTIONS] [-- MESSAGE]
hack/launch.sh task BRANCH [--harness H] [--agent SLUG] [--repo DIR] \
                    [--base REF] [--path DIR] [OPTIONS] [-- MESSAGE]
hack/launch.sh --help
```

| Command | Does                                                                                                                                                                                                                            |
| ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `up`    | Starts the orchestrator (`tier: orchestrator`, Zeus) in the space `agentheon`, tab `<slug>-<harness>`. The space is created on first use; a tab that exists is shown, never started twice.                                      |
| `task`  | Creates a worktree for `BRANCH` beside the main checkout of the repository (`<repo>.<branch>`, `/` as `-`), or reuses the branch's worktree, then starts Zeus or `--agent` in a space named after the branch, on that worktree. |

### Options

| Option                | Default                                        | Meaning                                                                      |
| --------------------- | ---------------------------------------------- | ---------------------------------------------------------------------------- |
| `--harness H`         | the deity's `harness:`, else `default_harness` | Harness: an id of `agentheon.toml`.                                          |
| `--agent SLUG`        | the orchestrator                               | (`task`) Deity to start: a roster slug.                                      |
| `--dir DIR`           | current folder                                 | (`up`) Folder Zeus starts in.                                                |
| `--repo DIR`          | current folder                                 | (`task`) Repository of the worktree.                                         |
| `--base REF`          | `HEAD`                                         | (`task`) Start point of a new branch.                                        |
| `--path DIR`          | `<repo>.<branch>` beside the main checkout     | (`task`) Worktree path, for a branch with no worktree yet.                   |
| `--space NAME`        | `agentheon` (`up`), the branch (`task`)        | Herdr space.                                                                 |
| `--permission-mode M` | `manual`                                       | Claude Code permission mode, always passed explicitly (#102 i1).             |
| `--no-focus`          | off                                            | Create the space or tab without showing it.                                  |
| `-n`, `--dry-run`     | off                                            | Print the launch; create and start nothing. Run-time checks become warnings. |
| `-- MESSAGE`          | none                                           | First message, typed in by Herdr once the session is ready.                  |

It needs Bash 4.4 or later, `jq`, and `git` for `task`. A dry run needs no
harness CLI and no Herdr.

### What it runs

The argv comes from `agentheon.toml`: `interactive` where the harness has one
(Codex, OpenCode: their `launch` is headless), else `launch`, with
`launch_env` and `persona_env`, and `{plugin}`, `{slug}`, `{persona}`,
`{model}` and `{root}` filled
([What the launcher and the bridge read](plugin.md#what-the-launcher-and-the-bridge-read)).
The launch notes of ADR-0007 are added per harness:

| Harness  | Added                                                                                                                         |
| -------- | ----------------------------------------------------------------------------------------------------------------------------- |
| claude   | `--plugin-dir <checkout>/plugins/agentheon`, `--permission-mode <mode>`                                                       |
| copilot  | `--plugin-dir`, `COPILOT_PLUGIN_DIR_ONLY=true` (and `--no-auto-update`, `COPILOT_AUTO_UPDATE=false` when the toml lacks them) |
| codex    | `--no-daemon` after `codex`, a top-level option                                                                               |
| opencode | `--standalone`                                                                                                                |

A deity with the `delegate` capability (Zeus, the executives) also gets the
`delegate()` server, `agentheon-bridge serve --root <checkout>`, named
`agentheon`, with `AGENTHEON_CALLER`, `AGENTHEON_HARNESS` and the
`HC_SESSION` / `HC_SOCKET` of the launching shell in its environment:

| Harness  | How                                                                                                                                                                              |
| -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| claude   | `--mcp-config '<json>' --strict-mcp-config`; the tool is `mcp__agentheon__delegate`.                                                                                             |
| opencode | `OPENCODE_CONFIG_CONTENT='{"mcp":{"servers":{"agentheon":…}}}'`, read after `OPENCODE_CONFIG_DIR`; the persona allows `agentheon_delegate` and its `_start`, `_wait`, `_cancel`. |
| hermes   | Not wired: Hermes takes MCP servers from a profile's config (`hermes mcp add`), not per launch (#98).                                                                            |

Codex, Copilot and Grok host specialists only, which never delegate, so the
launcher wires no server for them. Copilot still loads the plugin's own
`mcp.json` through `--plugin-dir`; that server refuses every call from a
specialist ([Plugin MCP entry](bridge.md#plugin-mcp-entry)).

The session runs in the Herdr App: `herdr-app do space.new` (a new space) or
`herdr-app do tab.new` (a new tab in it), with the argv as
`env KEY=VALUE ... <harness> ...`, the folder, and `focus`. The terminal
belongs to the window, not to the shell that ran the script.

### When it refuses

Nothing is created or started until every check passes.

| Checked                       | Refused when                                                                                                                                                                |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Always                        | An unknown deity or harness.                                                                                                                                                |
|                               | A tier the harness may not host (`eligible_tiers`): Zeus and the executives only on claude, opencode or hermes.                                                             |
|                               | An `interactive` argv that names no deity, for a deity other than the orchestrator (OpenCode's TUI).                                                                        |
|                               | A missing persona file or a plugin that is not rendered (`make plugin`); a placeholder it cannot fill.                                                                      |
|                               | `task`: an invalid branch name, an unknown `--base`, a path that exists, a folder outside a git work tree.                                                                  |
| At run time (dry run: warned) | No Herdr App window, or no `herdr-app`.                                                                                                                                     |
|                               | The harness CLI is not on `PATH`.                                                                                                                                           |
|                               | The server is wired and `agentheon-bridge` or `hc` is not on `PATH`, or `HC_SOCKET` is not set (`HC_SESSION` alone is not enough: the check below must not start a core).   |
|                               | The server is wired and the scope is not the window's core: it lacks a terminal of a local space the window shows, or labels it with another space and tab (live run only). |
|                               | The server is wired and `HC_SOCKET` is set to a path where no socket exists.                                                                                                |
|                               | Codex: the folder, its repository root and its main checkout are not trusted in `~/.codex/config.toml`.                                                                     |
|                               | Hermes: `$HERMES_HOME/profiles/<slug>/config.yaml` is missing.                                                                                                              |

### Make targets

| Command                                          | Runs                                                       |
| ------------------------------------------------ | ---------------------------------------------------------- |
| `make up HARNESS=claude`                         | `./hack/launch.sh up --harness claude`                     |
| `make task BRANCH=b AGENT=artemis HARNESS=codex` | `./hack/launch.sh task b --harness codex --agent artemis`  |
| `make launch-check`                              | `./hack/test-launch.sh`, in `make agents-check`            |

`DRY_RUN=1` adds `--dry-run`. `hack/test-launch.sh` dry-runs the launcher for
every harness and each refusal, with no harness CLI on `PATH`; the `Agents`
workflow runs it too (`Launcher dry runs`).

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

A deity with the `delegate` capability gets an `Agent(...)` allowlist that
leaves out every deity pinned to another harness than `claude` (Artemis,
`harness: codex`): it reaches those through `mcp__agentheon__delegate`, and its
prompt says so ([Delegation allowlist](plugin.md#delegation-allowlist)).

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
- [Start the pantheon from Herdr](../how-to/start-the-pantheon-from-herdr.md) —
  `hack/launch.sh`, step by step.
- [Cron catalog and schedule schema](crons.md) — what the gateway fires.
- [Agent catalog and profile schema](agents.md) — the frontmatter these scripts read.
- [Install the pantheon](../how-to/install-the-pantheon.md) — task-oriented walkthrough.
- Other `hack/` helpers (`gen-hermes-profiles.sh`, `gen-crons.sh`,
  `validate-agents.sh`, `validate-crons.sh`, …) are internal generators/linters,
  wired into the `Makefile`; run `make help` to list them.
