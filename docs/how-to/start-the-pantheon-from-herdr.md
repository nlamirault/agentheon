<!--
SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
SPDX-License-Identifier: Apache-2.0
-->

# How to Start the Pantheon from Herdr

> **How-to** — task-oriented. This guide starts Zeus, or any deity, in a
> [Herdr](https://herdr.dev) App space, in the harness you choose. The
> decision behind it is
> [ADR-0007](../decisions/0007-harness-agnostic-pantheon.md); every option is
> in the [scripts reference](../reference/scripts.md#hacklaunchsh--start-a-deity-from-herdr).

## Goal

- `up`: Zeus runs in a tab of the Herdr space `agentheon`, in Claude Code,
  OpenCode or Hermes.
- `task`: a branch gets its own git worktree and its own Herdr space, with Zeus
  or a deity you name running in it. Run one `task` per piece of work.

The launcher is `hack/launch.sh`. `./agentheon.sh up` and `./agentheon.sh task`
run it, and so do `make up` and `make task`. It needs no secrets and never
touches a Hermes home.

## Before you start

- **The Herdr App window is open.** The launcher asks the window what it
  shows (`herdr-app ls`) and never opens it.
- **You run the launcher from a terminal of the window's core.** It reads the
  Herdr Core scope there (`HC_SESSION`, `HC_SOCKET`) and hands it to the
  `delegate()` bridge, so that the deities Zeus delegates to start in the core
  your window shows. A terminal can belong to another core, for example one
  an agent started in its own Herdr Core session: before it starts Zeus or an
  executive, the launcher checks that the scope holds the window's terminals,
  each in its space and tab. It needs `HC_SOCKET` for that, which a Herdr
  terminal sets; from another terminal, export the `HC_SOCKET` of the
  window's core first.
- **The harness CLI is installed and logged in**: `claude`, `codex`, `copilot`,
  `grok`, `opencode` or `hermes`.
- **The personas are rendered.** They are committed under `plugins/agentheon/`;
  after a change to `agents/`, run `make plugin`. For Hermes, the profiles are
  installed with `./agentheon.sh install`
  ([Install the pantheon](install-the-pantheon.md)).
- **For Zeus or an executive on Claude Code or OpenCode, `agentheon-bridge` is
  on `PATH`.** Install it with `make bridge-install`
  ([bridge reference](../reference/bridge.md)).
- Bash 4.4 or later, `jq`, and `git` for `task`.

## Pick a harness

Zeus and the executives may only run where the harness itself restricts them to
read + delegate. The launcher refuses any other combination before it starts
anything.

| Harness  | Zeus and the executives | Specialists        |
| -------- | ----------------------- | ------------------ |
| claude   | yes                     | yes                |
| opencode | Zeus only (see below)   | through the bridge |
| hermes   | yes                     | yes                |
| codex    | no                      | yes                |
| copilot  | no                      | yes                |
| grok     | no                      | yes                |

The launcher starts an interactive session, one you can steer. OpenCode's TUI
has no `--agent` flag and starts its default agent, Zeus, so `task` refuses any
other deity there: those run in OpenCode through the bridge, with
`opencode run --agent`.

With no `--harness`, the deity's `harness:` applies, else the
`default_harness` of `agentheon.toml` (`hermes`).

## Preview the launch

Every command takes `--dry-run`, or `DRY_RUN=1` with `make`. It prints the
deity, the harness, the folder, the Herdr space and tab, the environment, the
argv and the exact `herdr-app` command, and starts nothing:

```bash
make up HARNESS=claude DRY_RUN=1
```

```text
🔵 dry run: nothing is created or started
deity     zeus (tier orchestrator, model tier deep: opus)
harness   claude (launch in agentheon.toml)
folder    <your folder>
space     agentheon (new), tab zeus-claude (new)
env
argv
  <path to claude>
  --agent
  agentheon:zeus
  --plugin-dir
  <checkout>/plugins/agentheon
  --permission-mode
  manual
  --mcp-config
  '{"mcpServers":{"agentheon":{"command":"agentheon-bridge","args":["serve","--root","<checkout>"],"env":{…}}}}'
  --strict-mcp-config
command
  herdr-app do space.new '{"name":"agentheon",…}'
```

A dry run reports what a live run would refuse as warnings, such as a missing
CLI or bridge, so it works on a machine with no harness installed.

## Start Zeus

```bash
make up HARNESS=claude
# or
./agentheon.sh up --harness claude --dir ~/code/my-project
```

The launcher creates the space `agentheon` on first use, with Zeus in the tab
`zeus-claude`, and prints the terminal to read or attach (`hc read <t>`,
`hc attach <t>`). Run it again and it shows that tab instead of starting a
second session. `up --harness opencode` adds a tab `zeus-opencode` to the same
space.

Zeus starts in the current folder, or in `--dir DIR`. To type a first message
for it once it is ready, put it after `--`:

```bash
./agentheon.sh up --harness claude -- "Plan the login rework"
```

## Start a task in its own worktree

```bash
make task BRANCH=fix/login-timeout AGENT=artemis HARNESS=codex
# or
./agentheon.sh task fix/login-timeout --agent artemis --harness codex -- "Reproduce the timeout"
```

The launcher:

1. Creates a worktree for the branch next to the repository's main checkout,
   as `<repo>.<branch>` with `/` written `-`, for example
   `my-project.fix-login-timeout`. A new branch starts from `HEAD`, or from
   `--base REF`; an existing branch, local or on one remote, is checked out. A
   branch that already has a worktree reuses it.
2. Opens a Herdr space named after the branch, on that worktree.
3. Starts the deity there, Zeus when you name none, in a tab
   `<slug>-<harness>`.

The worktree belongs to the repository of the current folder, or of
`--repo DIR`. The personas and `agentheon.toml` always come from the Agentheon
checkout that holds the launcher. Only `git worktree` is used.

## What each harness gets

Every argv comes from `agentheon.toml` (see
[What the launcher and the bridge read](../reference/plugin.md#what-the-launcher-and-the-bridge-read)),
with the launch notes of ADR-0007 on top:

| Harness  | Session                                                       | Launch notes                                                                     | `delegate()` server (Zeus, executives)                       |
| -------- | ------------------------------------------------------------- | -------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| claude   | `claude --agent agentheon:<slug>`                             | `--plugin-dir` from the checkout, `--permission-mode` (default `manual`)         | `--mcp-config` and `--strict-mcp-config`                     |
| copilot  | `copilot --no-auto-update --agent agentheon:<slug>`           | `--plugin-dir`, `COPILOT_AUTO_UPDATE=false`, `COPILOT_PLUGIN_DIR_ONLY=true`      | the plugin's own `mcp.json` only, which refuses a specialist |
| codex    | `codex -m <model> -c model_instructions_file=<persona>` (TUI) | `--no-daemon`, so its commands run inside Herdr Core                             | none: specialists only                                       |
| opencode | `opencode` (TUI), `OPENCODE_CONFIG_DIR` from the checkout     | `--standalone`, for the same reason                                              | `OPENCODE_CONFIG_CONTENT`, but the persona denies it (below) |
| grok     | `grok --agent <persona file>`                                 | the persona file must exist: Grok ignores a missing one                          | none: specialists only                                       |
| hermes   | `hermes -p <slug> chat`                                       | the profile must be installed                                                    | none: Hermes takes MCP servers from its config only          |

The server gets its caller from `AGENTHEON_CALLER` and `AGENTHEON_HARNESS`,
and the Herdr Core scope from `HC_SESSION` and `HC_SOCKET`, all set by the
launcher. The launcher never wires the server for a specialist: it does not
delegate, and in Grok a connected MCP server adds tools past the persona's
allowlist. Copilot loads the plugin's own `mcp.json` with `--plugin-dir`; that
server refuses every call from a specialist
([Plugin MCP entry](../reference/bridge.md#plugin-mcp-entry)).

## Answer trust and permission dialogs yourself

- **Codex** asks to trust a folder before its first launch there, and applies
  that trust to the repository root, the main checkout of a worktree. The
  launcher checks `~/.codex/config.toml` (or `$CODEX_HOME`) and refuses an
  untrusted folder; it never trusts one for you. Run `codex` once in the main
  checkout and choose to trust it.
- **Claude Code**, **Copilot** and **Grok** ask to trust a new folder, such as
  a fresh worktree, in the session itself: answer in the tab.
- **Claude Code** runs in `manual` mode by default, and the launcher
  pre-approves no tool, so expect a permission prompt before a `delegate()`
  call (not observed live: the bridge was not installed). Pass another
  `--permission-mode` only if you accept what it allows.

## Known gaps

- **No spending cap for an interactive Claude Zeus.** `--max-budget-usd` only
  works with `--print`, and is silently accepted in an interactive session
  (ADR-0007). Cap spending at the account.
- **Zeus's context is not isolated.** The launcher keeps the user's own MCP
  servers out with `--strict-mcp-config`, but does not pass
  `--setting-sources project`: that flag did not keep the user's `CLAUDE.md`
  out either (#102 i1), and it may drop the user-scope settings a session
  needs. Zeus is restricted by its tool allowlist, not by its context.
- **No power assertion.** A sleeping laptop stretches every delegation; the
  bridge's deadline counts the sleep and reports `deadline_exceeded`, never a
  PASS. To keep a Mac awake during a long run, run `caffeinate -i` yourself.
- **OpenCode Zeus cannot call `delegate()` yet.** OpenCode matches an MCP tool
  as `<server>_<tool>`, and Zeus's persona denies every action it does not
  allow, with no rule for `agentheon_delegate`. Zeus still delegates natively
  to the deities OpenCode hosts.
- **Hermes takes no MCP server per launch** (`hermes mcp add` writes the
  profile's config). A Hermes Zeus delegates through its Hermes toolsets
  ([#98](https://github.com/nlamirault/agentheon/issues/98)).
- **Claude Code with an installed plugin.** The session loads the checkout's
  plugin with `--plugin-dir`. If an `agentheon` plugin is also installed and
  enabled, the launcher warns: which copy wins was not verified.
- **One Herdr core.** The space `agentheon` lives in the core your window
  shows. A Herdr Core session of its own (`HC_SESSION=agentheon`) would be a
  core the window does not show. The scope check runs `hc ls`, which starts a
  stopped core, so it runs only once the window answered and only when
  `HC_SOCKET` is a socket that exists. Spaces on another machine are not
  compared.

## Stop

Close the tab or the space in the Herdr App: that ends its terminals. Remove a
task's worktree with `git worktree remove <path>` once its branch is merged.

## Troubleshooting

| Message                                                    | Fix                                                                                   |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `refused: zeus has tier orchestrator, and codex may host…` | Pick a harness from the table above.                                                  |
| `no Herdr App window`                                      | Open the Herdr App, then run the command again.                                       |
| `the <harness> CLI (<cli>) is not on PATH`                 | Install the harness CLI, or pick another `--harness`.                                 |
| `no <harness> persona for <slug>`                          | Run `make plugin`.                                                                    |
| `agentheon-bridge is not on PATH`                          | Run `make bridge-install`.                                                            |
| `no Herdr Core socket: HC_SOCKET is not set`               | Run from a terminal of the window's core, or export its `HC_SOCKET`.                  |
| `is not the core the window shows`                         | Export the `HC_SOCKET` of the window's core, or run from one of its terminals.        |
| `no Herdr Core listens at HC_SOCKET=…`                     | The socket does not exist: export the `HC_SOCKET` of a running core.                  |
| `Codex has not trusted <folder>`                           | Run `codex` in that folder once and trust it.                                         |
| `the Hermes profile <slug> is not installed`               | Run `./agentheon.sh install`.                                                         |
| `names no deity`                                           | OpenCode's TUI starts only Zeus; the deity runs in OpenCode through the bridge.       |
| `already checked out at <path>`                            | Drop `--path`: the branch's worktree is reused.                                       |

## See also

- [Scripts reference](../reference/scripts.md#hacklaunchsh--start-a-deity-from-herdr)
  — every option of `hack/launch.sh`.
- [Bridge reference](../reference/bridge.md) — the `delegate()` server.
- [Smoke-test the plugin in each harness](smoke-test-each-harness.md) — the
  install and persona checks behind each launch.
