<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# Bridge Reference

> **Reference** — the `delegate()` MCP server of
> [ADR-0007](../decisions/0007-harness-agnostic-pantheon.md). Source:
> [`bridge/`](../../bridge/), a Rust crate. `agentheon-bridge serve --help`
> lists the same flags.

The bridge is a stdio MCP server named `agentheon`. A caller (Zeus, an
executive) delegates to a deity that runs in another harness: the bridge checks
the guardrails, starts the deity in a Herdr Core (`hc`) terminal of its own,
gives it a handoff file, and returns the one verdict line of its result file,
or an explicit error. It never parses the terminal screen and never runs an
arbitrary command.

## Usage

```bash
make bridge-install    # cargo install --path bridge --locked: agentheon-bridge on PATH
make bridge-build      # cargo build --release, in bridge/
make bridge-check      # cargo fmt --check, clippy -D warnings, cargo test
agentheon-bridge serve --root <agentheon checkout>
```

`make bridge-install` puts the binary in `$CARGO_INSTALL_ROOT/bin`, by default
`~/.cargo/bin`, which must be on the `PATH` of the harness that starts the
server: the plugin's [MCP entry](#plugin-mcp-entry) names the bare command
`agentheon-bridge`. A path install replaces the binary on every run, at the
same version, so rerun it after each change to `bridge/`.

A harness starts it as an MCP server. Its tools then show as
`mcp__agentheon__delegate` in Claude Code when the launcher
([#97](https://github.com/nlamirault/agentheon/issues/97)) passes the server
as `agentheon` with `--mcp-config`. The launcher, `hack/launch.sh`
([scripts reference](scripts.md#hacklaunchsh--start-a-deity-from-herdr)),
starts the server for Zeus and the executives as
`agentheon-bridge serve --root <checkout>`: in Claude Code with `--mcp-config`
and `--strict-mcp-config`, in OpenCode through `OPENCODE_CONFIG_CONTENT`, with
the caller and the Herdr scope set explicitly.

## Contract with the launcher

The launcher ([#97](https://github.com/nlamirault/agentheon/issues/97)) and
the plugin rely on these names; a change to one of them is a change to both
sides.

| Item              | Value                                                                                        |
| ----------------- | -------------------------------------------------------------------------------------------- |
| Binary            | `agentheon-bridge`, on `PATH` (`make bridge-install`).                                       |
| Subcommand        | `serve`, MCP on stdio.                                                                       |
| Checkout          | `--root <checkout>`; without it, `AGENTHEON_ROOT`. `--root` wins when both are set.          |
| MCP server name   | `agentheon`: the Claude Code tool is `mcp__agentheon__delegate`.                             |
| Caller identity   | `AGENTHEON_CALLER` (slug) and `AGENTHEON_HARNESS` in the server's environment.               |
| Herdr scope       | `HC_SESSION` or `HC_SOCKET` (with `HC_SCOPE`, `HC_TERMINAL_ID`) in the server's environment. |
| Working directory | `--workdir`; without it, `AGENTHEON_WORKDIR`, else the server's current directory.           |

## Command line: `agentheon-bridge serve`

| Flag                          | Default                                          | Meaning                                                                                                                                                                                                            |
| ----------------------------- | ------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `--root DIR`                  | `$AGENTHEON_ROOT`                                | Agentheon checkout: `agents/*/README.md`, `agentheon.toml` and `team/handoff-template.md` are read from it, again on every call. With neither, the server starts and refuses every delegation (`root_unresolved`). |
| `--workdir DIR`               | `$AGENTHEON_WORKDIR`, else the current directory | Working directory of the delegated deities. A current directory inside `$PLUGIN_ROOT` (an installed plugin copy) does not count: every delegation is refused (`workdir_unresolved`).                               |
| `--state-dir DIR`             | `<workdir>/.agentheon/jobs`                      | One directory per job. It holds a `.gitignore` that ignores everything.                                                                                                                                            |
| `--deadline S`                | `900`                                            | Deadline of a call that names none, in seconds.                                                                                                                                                                    |
| `--max-deadline S`            | `3600`                                           | Longest `deadline_s` a call may ask for.                                                                                                                                                                           |
| `--grace S`                   | `15`                                             | Seconds past the deadline before the watchdog stops the deity.                                                                                                                                                     |
| `--progress-every S`          | `30`                                             | Seconds between two `notifications/progress`; `0` sends none.                                                                                                                                                      |
| `--status-every S`            | `5`                                              | Seconds between two `hc get` lookups of a deity's terminal.                                                                                                                                                        |
| `--hc PROGRAM`                | `hc`                                             | The Herdr Core command.                                                                                                                                                                                            |
| `--terminal-prefix P`         | `agentheon`                                      | Prefix of the terminal names: `<prefix>-<slug>-<6 hex>`, at most 32 characters.                                                                                                                                    |
| `--allow-default-herdr-scope` | off                                              | Use `hc`'s default core when neither `HC_SESSION` nor `HC_SOCKET` is set.                                                                                                                                          |
| `--log-level L`               | `info`                                           | Log level on stderr. stdout carries the MCP stream only.                                                                                                                                                           |

## Environment

The caller's identity comes from the server's environment, set by the plugin
or the launcher, never from tool arguments: a deity cannot claim another's
`handoffs`.

| Variable                     | Meaning                                                                                                 |
| ---------------------------- | ------------------------------------------------------------------------------------------------------- |
| `AGENTHEON_CALLER`           | Slug of the calling deity. Unset: every call is refused (`caller_unset`).                               |
| `AGENTHEON_HARNESS`          | Harness the caller runs in. Unset: every call is refused (`caller_harness_unset`); it is never guessed. |
| `AGENTHEON_ROOT`             | Agentheon checkout when `--root` is not given.                                                          |
| `AGENTHEON_WORKDIR`          | Working directory of the deities when `--workdir` is not given.                                         |
| `PLUGIN_ROOT`                | Set by an Agent Plugins client for a plugin's server: the installed plugin, never a working directory.  |
| `HC_SESSION`, `HC_SOCKET`    | Herdr Core scope. One of them is required, unless `--allow-default-herdr-scope`.                        |
| `HC_SCOPE`, `HC_TERMINAL_ID` | Recorded with the scope when set. `HC_TERMINAL_ID` makes the caller's terminal the deity's parent.      |

The Herdr scope is recorded in each job file and set explicitly on every `hc`
call made for that job, including the watchdog's and a re-attached job's. No
`HC_*` variable is inherited: Codex does not pass them to MCP servers.

## Tools

| Tool              | Arguments                                   | Returns                                                                                   |
| ----------------- | ------------------------------------------- | ----------------------------------------------------------------------------------------- |
| `delegate`        | `deity`, `handoff`, `deadline_s` (optional) | The outcome. Sends progress while it runs; `notifications/cancelled` stops the deity.     |
| `delegate_start`  | `deity`, `handoff`, `deadline_s` (optional) | `{job, status: running, terminal, deadline_s}` at once.                                   |
| `delegate_wait`   | `job`, `timeout` (1 to 600 s, default 50)   | `{status: running, elapsed_s}`, or the outcome. Cancelling a wait leaves the job running. |
| `delegate_cancel` | `job`                                       | The outcome, `cancelled` unless the job had already ended.                                |

`handoff` is the text of section 1 of
[`team/handoff-template.md`](../../team/handoff-template.md); the bridge
writes it to the job directory, since Zeus has no write tool, with a copy of
section 2 that the deity follows for its result file. Both sit in the deity's
working directory, so no harness asks for access to another directory. A caller with a
short tool-call timeout (Codex: about 60 s) uses `delegate_start` and
`delegate_wait`; a caller that keeps long calls alive (Claude Code) may use
`delegate`.

Every result carries `structuredContent` and the same JSON as text.

## Outcome

The outcome holds `job`, `status`, `verdict` (with `done` only), `late_verdict`
(a verdict found after the job ended otherwise), `error`, `caller`, `deity`,
`harness`, `terminal`, `address`, `result_file`, `elapsed_s`, `deadline_s`,
`overrun_s`, `reported_after_deadline_s`, `watchdog_fired` and `pauses` (gaps
seen by the heartbeat, `host_sleep` or `process_stalled`).

| `status`            | `isError` | Meaning                                                                                          |
| ------------------- | --------- | ------------------------------------------------------------------------------------------------ |
| `done`              | false     | The result file holds one verdict line, read before the deadline: `verdict` is `PASS` or `FAIL`. |
| `running`           | false     | `delegate_wait` timed out: call it again.                                                        |
| `deadline_exceeded` | true      | The deadline passed first, or the watchdog fired (`watchdog_fired`).                             |
| `cancelled`         | true      | The call or the job was cancelled.                                                               |
| `launch_failed`     | true      | `hc run` failed. Nothing is cleaned up after a launch the job did not make.                      |
| `no_verdict`        | true      | The deity exited without exactly one verdict line.                                               |
| `blocked`           | true      | The terminal waits on a dialog or a permission prompt. The bridge never answers one.             |
| `failed`            | true      | The bridge could not run the job (unreadable checkout, terminal gone).                           |
| `refused`           | true      | A guardrail refused the call before any process started: see `code`.                             |

A FAIL verdict is `done`: the delegation worked and the gate said no.

## Who may delegate to whom

| Caller (`AGENTHEON_CALLER`) | May delegate to                                                                                                        |
| --------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| Zeus (`tier: orchestrator`) | Every deity reachable through `handoffs`, transitively, itself left out: the set of `closure` in `hack/gen-plugin.sh`. |
| An executive                | Its direct `handoffs`.                                                                                                 |
| A specialist                | Nobody: it has no `delegate` capability (`caller_cannot_delegate`).                                                    |

The caller is fixed for the server process, and an MCP `tools/call` names no
subagent: in a Zeus session, an executive that runs as Zeus's native subagent
calls as `zeus`. So the bridge cannot hold the two-tier rule of
[ADR-0004](../decisions/0004-executive-tier.md) for a session's bridge calls:
it is a prompt rule there, as it is for a Claude Zeus's native subagents
([ADR-0007](../decisions/0007-harness-agnostic-pantheon.md), amendment of
2026-12-04). Every other guardrail below applies to a transitive target as to
a direct one.

A deity pinned to a harness (`harness:`) is left out of the native subagent
allowlists of every other harness, so a caller there reaches it through this
bridge only ([Delegation allowlist](plugin.md#delegation-allowlist)). Artemis is
pinned to `codex`.

## Refusals

Checked in this order, before any process starts. The harness is the deity's
`harness:`, else the caller's harness.

| `code`                   | Refused because                                                                                                                                                                                                                 |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `root_unresolved`        | Neither `--root` nor `AGENTHEON_ROOT` names the checkout.                                                                                                                                                                       |
| `caller_unset`           | `AGENTHEON_CALLER` is not set.                                                                                                                                                                                                  |
| `unknown_caller`         | `AGENTHEON_CALLER` is not a roster slug.                                                                                                                                                                                        |
| `caller_harness_unset`   | `AGENTHEON_HARNESS` is not set.                                                                                                                                                                                                 |
| `caller_cannot_delegate` | The caller has no `delegate` capability: only Zeus and the executives delegate; a specialist's `handoffs` name its next hops.                                                                                                   |
| `unknown_deity`          | `deity` is not a roster slug.                                                                                                                                                                                                   |
| `not_in_handoffs`        | The caller may not reach `deity` ([Who may delegate to whom](#who-may-delegate-to-whom)): no chain of `handoffs` leads from Zeus to it, or it is not a direct handoff of another caller.                                        |
| `unknown_harness`        | The resolved harness has no `[harness.<id>]` table.                                                                                                                                                                             |
| `ineligible_tier`        | The resolved harness may not host the deity's tier (`eligible_tiers`).                                                                                                                                                          |
| `no_model`               | The resolved harness has no model for the deity's `model:` tier.                                                                                                                                                                |
| `unsupported_launch`     | The harness has no `launch` or no `task`; its `task` breaks the `{task}` rule; an argv or environment entry needs a value the bridge cannot fill (see [Launch argv](#launch-argv)); or an environment entry is not `KEY=VALUE`. |
| `missing_persona`        | The harness has a `persona` and the deity's file does not exist (not rendered: the tier is not eligible there).                                                                                                                 |
| `invalid_handoff`        | `handoff` does not open with the heading of section 1 of the template (`# Handoff`), or is larger than 256 KiB.                                                                                                                 |
| `herdr_scope_unresolved` | No Herdr Core scope (see Environment).                                                                                                                                                                                          |
| `workdir_unresolved`     | The server runs inside an installed plugin and neither `--workdir` nor `AGENTHEON_WORKDIR` is set.                                                                                                                              |
| `invalid_arguments`      | A missing or malformed argument, or a job id that is not `[a-z0-9-]`.                                                                                                                                                           |
| `unknown_job`            | No job file for that id.                                                                                                                                                                                                        |
| `not_your_job`           | Another caller started the job.                                                                                                                                                                                                 |

## Job directory

`<state-dir>/<job id>/`, with a job id of the form `<unix seconds>-<6 hex>`:

| File                                | Written by        | Content                                                                                                    |
| ----------------------------------- | ----------------- | ---------------------------------------------------------------------------------------------------------- |
| `job.json`                          | bridge            | Job state: caller, deity, harness, terminal name and address, Herdr scope, deadline, result path, outcome. |
| `handoff.md`                        | bridge            | The `handoff` argument, verbatim.                                                                          |
| `verdict-template.md`               | bridge            | Section 2 of `team/handoff-template.md`, the format of the result file.                                    |
| `result.md`                         | deity             | Section 2 of the handoff template: exactly one `# Verdict: PASS` or `# Verdict: FAIL` line.                |
| `cancel`                            | `delegate_cancel` | Cancel request, seen by a monitor in another bridge process.                                               |
| `done`                              | bridge            | Cleanup finished: the watchdog stands down.                                                                |
| `watchdog.json`                     | watchdog          | Marker: the watchdog fired, with the exit codes of its `hc` calls.                                         |
| `screen.txt`, `screen-watchdog.txt` | bridge, watchdog  | The deity's last screen, for diagnosis only. Never parsed.                                                 |

`delegate_wait` re-attaches to a job from its job file after a bridge restart:
a running job with no live monitor is adopted and watched from where the job
file left it, without a second launch.

## Deadline

- Measured on `CLOCK_MONOTONIC` on macOS and `CLOCK_BOOTTIME` on Linux, the
  clocks that keep counting while the host sleeps. `std::time::Instant` does
  not on macOS. No wait lasts longer than 500 ms between two readings.
- Checked on every turn before the verdict: a verdict written after the
  deadline is `late_verdict` with status `deadline_exceeded`, never `done`.
- Every `hc` call has a timeout (30 s; 20 s in the watchdog).
- The watchdog is a process of its own, in its own process group: at the
  deadline plus `--grace` it saves the screen, runs `hc kill` and `hc rm` on
  the job's terminal address, and writes `watchdog.json`, even when the bridge
  is stopped.

## Launch argv

The bridge builds the deity's command from its harness's table in
`agentheon.toml`, read again on every call:

```text
env <launch_env> <persona_env> AGENTHEON_CALLER=<slug> AGENTHEON_HARNESS=<harness>  <launch>  <task>
```

- `{slug}` is the deity's slug; `{plugin}` the root `plugin`; `{model}` the
  model of the deity's `model:` tier in `[harness.<id>.models]`; `{root}` the
  absolute path of the checkout; `{persona}` the absolute path of `persona`
  under the checkout, `{slug}` filled. They are allowed in `launch`,
  `launch_env` and `persona_env`.
- `{task}` is allowed in `task` only, which must hold it once, as the argument
  after `--` or bound as `--<option>={task}`, the rule of
  `hack/validate-agents.sh`: a task that starts with `-` is never a flag. The
  task is the prompt below, as one argument; it is never scanned for
  placeholders.
- Each value is filled in one pass: a value that holds `{…}` stays as it is.
- When the harness has a `persona`, its file must exist before anything
  starts (`missing_persona`): Grok answers with its default agent when the
  `--agent` file is missing.
- The deity's own identity comes last in the `env` prefix, so nothing
  overrides it: a bridge started in the deity's session, such as the
  plugin's [MCP entry](#plugin-mcp-entry), acts as the deity, with its own
  `handoffs`, never as its caller or as an identity exported in the login
  environment. A Herdr Core program does not inherit the bridge's
  environment ("The caller's identity is not forwarded", `hc --skill`): it
  gets the core's login session environment.

The prompt tells the deity where the handoff is, where to write its result
file and which verdict format to follow, relative to the working directory.

## Harnesses today

Every harness of `agentheon.toml` launches: the argv below is the one
`bridge/src/guard.rs` builds from the repository's table for Artemis, a
specialist with `model: standard` (`every_repository_harness_launches_a_specialist`).
`<root>` is the checkout, `T` the task, and `<id>` the deity's identity,
`AGENTHEON_CALLER=artemis AGENTHEON_HARNESS=<harness>`.

| Harness    | Launch argv                                                                                                                | Live result                                                                                                                                                                                                                                                                                                                   |
| ---------- | -------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `claude`   | `env <id> claude --agent agentheon:artemis -p -- T`                                                                        | Not run. Needs the plugin installed in Claude Code; `agentheon.toml` passes no `--permission-mode`, which a headless run may need to write the result file.                                                                                                                                                                   |
| `codex`    | `env <id> codex exec --ephemeral -m gpt-6.2-sol -c model_instructions_file=<root>/plugins/agentheon/codex/artemis.md -- T` | Not run. `agentheon.toml` passes no `--sandbox`, and `codex exec` "runs in a read-only sandbox" by default (Codex docs, non-interactive mode): the deity cannot write its result file until the launch adds `--sandbox workspace-write`.                                                                                      |
| `copilot`  | `env COPILOT_AUTO_UPDATE=false <id> copilot --no-auto-update --agent agentheon:artemis --prompt=T`                         | Not run. Needs the plugin installed in Copilot.                                                                                                                                                                                                                                                                               |
| `grok`     | `env <id> grok --agent <root>/plugins/agentheon/grok/artemis.md --single=T`                                                | Not run.                                                                                                                                                                                                                                                                                                                      |
| `hermes`   | `env <id> hermes -p artemis chat --oneshot --query=T`                                                                      | Not run. Needs the profile installed in the Hermes home (`agentheon.sh install`).                                                                                                                                                                                                                                             |
| `opencode` | `env OPENCODE_CONFIG_DIR=<root>/plugins/agentheon/opencode <id> opencode run --standalone --agent artemis -- T`            | Without `--standalone`, one live run (Hyperion → Artemis) ended `no_verdict` in 5.7 s; the screen said `Agent not found: "artemis"`: a running OpenCode background service keeps its own config and ignores `OPENCODE_CONFIG_DIR`. With `--standalone`: not run live; `opencode debug agents --standalone` lists every deity. |

"Not run" means no live delegation, to save model turns: the argv is checked
by the tests, not the deity's run. Whether a headless deity may write its
result file depends on each harness's permission defaults; a deity that
cannot ends `no_verdict` or `blocked`, never a success.

## Plugin MCP entry

`hack/gen-plugin.sh` writes `plugins/agentheon/mcp.json`, the Agent Plugins
1.0.0 MCP configuration (specification tag `v1.0.0` of
`agentplugins/agent-plugins-spec`, section 7.2; schema
`schemas/1.0.0/mcp.schema.json`):

```json
{
  "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json",
  "mcpServers": {
    "agentheon": {
      "type": "stdio",
      "command": "agentheon-bridge",
      "args": ["serve"]
    }
  }
}
```

It passes no `--root`, because no path from the plugin reaches the checkout:

- An installed plugin is usually a copy of `plugins/agentheon/` alone: Claude
  Code installs into `~/.claude/plugins/cache/<marketplace>/<plugin>/<version>/`,
  Codex 0.173.0 into `$CODEX_HOME/plugins/cache/agentheon/agentheon/1.0.0`, and
  Copilot copies a plugin from a remote marketplace into
  `~/.copilot/installed-plugins/`. Only a local marketplace is loaded in place
  by Copilot 1.0.118 ("loaded live from …/plugins/agentheon, nothing was
  copied").
- A client expands only `${PLUGIN_ROOT}` and `${PLUGIN_DATA}`, in `args`,
  `env` and `cwd`, and "MUST NOT perform any other placeholder or
  environment-variable expansion" (section 9.2), so `${AGENTHEON_ROOT}` in
  `args` would reach the bridge as literal text.

So the server reads its checkout from `AGENTHEON_ROOT`, and its working
directory from `AGENTHEON_WORKDIR`: a client starts a plugin's server in the
plugin root (section 7.2.1; Codex shows that `cwd`), and the bridge never runs
a deity there.

| Harness                    | Loads `mcp.json`                                                                                 |
| -------------------------- | ------------------------------------------------------------------------------------------------ |
| GitHub Copilot CLI 1.0.118 | Yes: `copilot mcp get agentheon` shows `agentheon-bridge serve`, source plugin `agentheon`.      |
| Codex 0.173.0              | Yes: `codex mcp list` shows `agentheon-bridge serve`, `cwd` the installed copy.                  |
| Claude Code 2.1.331        | No: it reads a plugin's `.mcp.json`; `claude plugin validate --json` lists no MCP server.        |
| Grok Build 1.0.97          | No: `grok inspect --json` shows `"mcpServers": 0` for the plugin.                                |

Limits:

- The entry works only when the client passes `AGENTHEON_ROOT`,
  `AGENTHEON_WORKDIR`, `AGENTHEON_CALLER`, `AGENTHEON_HARNESS` and the Herdr
  scope to the server. The specification lets a client sanitize the
  environment, and Codex does not pass the caller's `HC_*` variables. A
  missing value refuses every call; it never starts a deity elsewhere.
- Copilot, Codex and Grok host specialists only, and no specialist has the
  `delegate` capability: in those harnesses the entry serves a human who sets
  the variables, not a deity. A deity the bridge starts carries its own
  identity ([Launch argv](#launch-argv)), so a specialist's plugin server
  refuses every call (`caller_cannot_delegate`).
- Claude Code gets the server from the launcher's `--mcp-config` as
  `agentheon`, the name the rendered allowlists use
  (`mcp__agentheon__delegate`). A plugin `.mcp.json` would add it as a plugin
  server, under another tool name, which `--strict-mcp-config` drops anyway
  (ADR-0007).
