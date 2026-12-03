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
make bridge-build      # cargo build --release, in bridge/
make bridge-check      # cargo fmt --check, clippy -D warnings, cargo test
bridge/target/release/agentheon-bridge serve --root <agentheon checkout>
```

A harness starts it as an MCP server. Its tools then show as
`mcp__agentheon__delegate` in Claude Code. The server entry of the plugin
comes with #94, the launcher with #97.

## Command line: `agentheon-bridge serve`

| Flag                          | Default                     | Meaning                                                                                                                          |
| ----------------------------- | --------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `--root DIR`                  | required                    | Agentheon checkout: `agents/*/README.md`, `agentheon.toml` and `team/handoff-template.md` are read from it, again on every call. |
| `--workdir DIR`               | current directory           | Working directory of the delegated deities.                                                                                      |
| `--state-dir DIR`             | `<workdir>/.agentheon/jobs` | One directory per job. It holds a `.gitignore` that ignores everything.                                                          |
| `--deadline S`                | `900`                       | Deadline of a call that names none, in seconds.                                                                                  |
| `--max-deadline S`            | `3600`                      | Longest `deadline_s` a call may ask for.                                                                                         |
| `--grace S`                   | `15`                        | Seconds past the deadline before the watchdog stops the deity.                                                                   |
| `--progress-every S`          | `30`                        | Seconds between two `notifications/progress`; `0` sends none.                                                                    |
| `--status-every S`            | `5`                         | Seconds between two `hc get` lookups of a deity's terminal.                                                                      |
| `--hc PROGRAM`                | `hc`                        | The Herdr Core command.                                                                                                          |
| `--terminal-prefix P`         | `agentheon`                 | Prefix of the terminal names: `<prefix>-<slug>-<6 hex>`, at most 32 characters.                                                  |
| `--allow-default-herdr-scope` | off                         | Use `hc`'s default core when neither `HC_SESSION` nor `HC_SOCKET` is set.                                                        |
| `--log-level L`               | `info`                      | Log level on stderr. stdout carries the MCP stream only.                                                                         |

## Environment

The caller's identity comes from the server's environment, set by the plugin
or the launcher, never from tool arguments: a deity cannot claim another's
`handoffs`.

| Variable                     | Meaning                                                                                                 |
| ---------------------------- | ------------------------------------------------------------------------------------------------------- |
| `AGENTHEON_CALLER`           | Slug of the calling deity. Unset: every call is refused (`caller_unset`).                               |
| `AGENTHEON_HARNESS`          | Harness the caller runs in. Unset: every call is refused (`caller_harness_unset`); it is never guessed. |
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

## Refusals

Checked in this order, before any process starts. The harness is the deity's
`harness:`, else the caller's harness.

| `code`                   | Refused because                                                                                                 |
| ------------------------ | --------------------------------------------------------------------------------------------------------------- |
| `caller_unset`           | `AGENTHEON_CALLER` is not set.                                                                                  |
| `unknown_caller`         | `AGENTHEON_CALLER` is not a roster slug.                                                                        |
| `caller_harness_unset`   | `AGENTHEON_HARNESS` is not set.                                                                                 |
| `unknown_deity`          | `deity` is not a roster slug.                                                                                   |
| `not_in_handoffs`        | `deity` is not in the caller's `handoffs`.                                                                      |
| `unknown_harness`        | The resolved harness has no `[harness.<id>]` table.                                                             |
| `ineligible_tier`        | The resolved harness may not host the deity's tier (`eligible_tiers`).                                          |
| `no_model`               | The resolved harness has no model for the deity's `model:` tier.                                                |
| `unsupported_launch`     | The launch argv needs a placeholder other than `{slug}`, or a `launch_env` entry is not `KEY=VALUE`.            |
| `invalid_handoff`        | `handoff` does not open with the heading of section 1 of the template (`# Handoff`), or is larger than 256 KiB. |
| `herdr_scope_unresolved` | No Herdr Core scope (see Environment).                                                                          |
| `invalid_arguments`      | A missing or malformed argument, or a job id that is not `[a-z0-9-]`.                                           |
| `unknown_job`            | No job file for that id.                                                                                        |
| `not_your_job`           | Another caller started the job.                                                                                 |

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

## Harnesses today

| Harness             | Launch today                                                                                                                                                                                                         |
| ------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `opencode`          | Yes: `opencode run --agent {slug}` takes the task as its message. OpenCode finds the deity only where its agents are installed, such as `OPENCODE_CONFIG_DIR` from `persona_env`, which the bridge does not set yet. |
| `hermes`            | Starts, but `hermes chat` takes the task with `-q`: `task` in `agentheon.toml` now says so, the bridge does not read it yet, so the job ends `no_verdict`.                                                           |
| `claude`, `copilot` | Refused (`unsupported_launch`): `{plugin}` comes from the root `plugin` key, which the bridge does not read yet.                                                                                                     |
| `codex`, `grok`     | Refused (`unsupported_launch`): `{persona}` (and `{model}` for Codex) come from `persona` and `[.models]`, which the bridge does not read yet.                                                                       |

The task is appended to the launch argv as its last argument. The keys the
bridge must read next are listed in
[What the launcher and the bridge read](plugin.md#what-the-launcher-and-the-bridge-read).
