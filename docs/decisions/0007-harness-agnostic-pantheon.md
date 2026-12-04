---
adr: 0007
status: ✅ Accepted
deciders: Nicolas Lamirault
consulted:
informed:
date: 2026-12-02
spdx-license: Apache-2.0
---

# ADR-0007: Harness-Agnostic Pantheon on Herdr

> **Amended on 2026-12-04 ([#96][i96]).** Zeus reaches every deity of its
> `handoffs`, transitively, through the bridge; a deity pinned to a harness is
> never a native subagent elsewhere; the OpenCode personas that delegate allow
> the bridge's tools. See
> [Amendment of 2026-12-04](#amendment-of-2026-12-04-cross-harness-routing).

## Context

Every deity is a Hermes profile today: `agentheon.sh` creates one profile per
deity, Zeus and the executives are restricted with Hermes toolsets
([ADR-0001](0001-zeus-as-sole-orchestrator.md),
[ADR-0004](0004-executive-tier.md)), and crons, the messaging gateway and
secrets run on Hermes ([ADR-0003](0003-secret-management.md),
[ADR-0005](0005-multiplex-cron-gateway.md),
[ADR-0006](0006-zeus-as-sole-messenger.md)). The frontmatter of
`agents/<slug>/README.md` also encodes Claude names (`model: opus`,
`tools: [Task, Read]`) and Hermes names (`toolsets:`). So the pantheon cannot
run in Claude Code, Codex, GitHub Copilot, Grok Build or OpenCode, and cannot be
operated from a [Herdr](https://herdr.dev) session.

Epic [#90][i90] sets the target: the operator starts Herdr, picks a principal
harness, and launches Zeus in it; each deity runs in a harness of its own
choosing. Two load-bearing questions had to be answered with evidence first:

- **Can each harness host a deity as a persona and hold the tier guarantee?**
  ADR-0001 and ADR-0004 make Zeus and the executives read + delegate only, with
  no shell. That guarantee is worth something only where the harness itself
  enforces it.
- **Can a delegation cross harnesses and survive a long task?** Native
  subagents stay inside one harness, and a gate verdict (Artemis, Argus, Themis)
  must come back as PASS or FAIL, never as a guess.

Two spikes answered them: [#92][i92] (cross-harness delegation and per-harness
personas) and [#102][i102] (interactive Zeus, long delegations, Codex hop,
Copilot scoping). Their findings are kept on the unmerged evidence branch of
PR [#101][pr101] and are linked here at a pinned commit:
[spike #92 findings][f92] and [spike #102 findings][f102]. Every cell of the
guarantee table below cites a case from them, written `#92 c7` or `#102 c1`
(case ids repeat across the two spikes, so the spike number is part of the id).

### What the spikes verified

Versions that ran the spikes, from their `evidence/versions.txt`:

```text
claude    2.1.331 (Claude Code)
codex     codex-cli 0.172.0 (#92), 0.173.0 (#102)
copilot   GitHub Copilot CLI 1.0.117 (1.0.118 after an auto-update during #92)
grok      grok 1.0.97
opencode  opencode v2.4.1
hermes    Hermes Agent 2026.9.24
herdr     herdr 0.9.5
hc        hc 0.1.22
```

The guarantees depend on these versions: Codex 0.173.0 reports its state to
`hc` where 0.172.0 did not (#102 x1).

- **Claude Code** enforces an `Agent(<type>)` allowlist on the main thread only,
  and that list binds every nested level: an executive's own `Agent(...)` list
  is ignored (#92 c1, c7). With a bare `Agent`, an executive spawned
  `general-purpose`, which has Bash (#92 c10).
- **OpenCode** enforces a per-agent subagent allowlist at every level, and its
  permission rules remove write and shell tools (#92 o1, o2, o3).
- **GitHub Copilot**'s `agent` tool is a `task` tool over every built-in and
  model-invocable agent; a Zeus restricted to read, agent and delegate
  dispatched the built-in `explore` agent, which has `bash` (#102 c1).
- **Codex** can only read files through its shell, and no documented key
  removes `apply_patch` (#92 AC4). **Grok Build** keeps its built-in tools to
  the allowlist, but connected MCP servers add tools past it (#92 g1, g2).
- **Transport**: a Claude Zeus called a `delegate` MCP tool that started an
  OpenCode Artemis through Herdr Core (`hc`), and read its PASS and FAIL
  verdicts from a result file (#92 x3, x4); the Codex hop passed in both TUI
  and `codex exec` modes (#102 x1, x1e).
- **Long tasks**: an interactive Claude Zeus held a 600 s delegation, because
  Claude moves an MCP call to a background task after 120 s (#102 l1). A
  synchronous call fails when the caller's tool timeout is shorter than the
  task (#102 l2; Codex at about 60 s, #102 k3); an asynchronous start + wait
  completed under the same limits (#102 l4, k4).
- **Deadline**: #92's 459 s overrun was a 448 s host idle sleep. On macOS,
  Python's `time.monotonic()` is `CLOCK_UPTIME_RAW` and stops during sleep;
  `CLOCK_MONOTONIC` keeps counting. A bridge stopped past its deadline reported
  `deadline_exceeded`, never PASS (#102 AC4, d1).

The decision: how does Agentheon run each deity in a harness of its choosing,
delegate across harnesses, and keep the tier guarantees of ADR-0001 and
ADR-0004?

## Considered Options

1. **Harness-agnostic pantheon on Herdr.** An optional `harness:` per deity.
   Delegation within one harness uses its native subagents; delegation across
   harnesses goes through a `delegate()` MCP tool backed by Herdr. A per-harness
   guarantee table decides which tiers each harness may host.
2. **Status quo: Hermes only.** Every deity stays a Hermes profile; other
   harnesses are not supported.
3. **One harness per session.** Every deity runs in the harness Zeus was
   launched in; delegation is always native and never crosses harnesses.

## Pros and Cons

### 1. Harness-agnostic pantheon on Herdr (chosen)

**Pros:**

- ✅ Each deity runs in the harness that suits it, and delegation within one
  harness stays native, with no extra hop.
- ✅ One MCP contract that every tested caller could call: Claude, Copilot and
  Codex (#102 l1, c3, k4).
- ✅ The tier guarantee is enforced by the harness, or the deity is rejected; the
  guarantee table makes each harness's limits explicit.
- ✅ Verified end to end with both gate verdicts (#92 x3, x4; #102 x1).
- ✅ Hermes keeps what only it provides: crons, the gateway and secrets.

**Cons:**

- ❌ More moving parts: a bridge, a launcher, generators and a per-harness
  config file.
- ❌ Guarantees differ per harness: Claude is partial, and three harnesses can
  host specialists only.
- ❌ A cross-harness hop costs a process start and a terminal per delegation.
- ❌ An interactive Claude Zeus has known budget and isolation gaps (see
  Consequences).

### 2. Status quo: Hermes only

**Pros:**

- ✅ Works today; crons, the gateway and secrets are proven.
- ✅ One runtime to reason about.

**Cons:**

- ❌ The pantheon cannot run in any other harness, nor be operated from Herdr.
- ❌ The frontmatter keeps Claude and Hermes names that no other harness can
  consume.

### 3. One harness per session

**Pros:**

- ✅ No bridge: every delegation is a native subagent.

**Cons:**

- ❌ A deity cannot use a harness other than Zeus's, for example a Codex
  specialist under a Claude Zeus.
- ❌ A session launched in Codex, Copilot or Grok cannot restrict Zeus and the
  executives at all (#92 AC4, #102 c1): the tier guarantee would depend on the
  operator's choice of harness.

## Decision

We adopt **Option 1 — a harness-agnostic pantheon operated from Herdr.**

### Harness per deity

`harness:` is an optional frontmatter field (schema in [#93][i93]). **An unset
`harness:` resolves to the caller's harness**: the harness of the deity that
delegates, not the session principal (the harness Zeus was launched in).

- Fewer crossings. In the chain Zeus (claude) → Hyperion (unset) → Artemis
  (`harness: opencode`) → Asclepius (unset), the session principal resolves
  Asclepius to claude and the chain crosses harnesses twice; the caller's rule
  runs Asclepius as a native subagent inside Artemis's OpenCode session, one
  crossing (#92, "What an unset `harness:` should resolve to").
- Each harness bundle can be rendered ahead of time with every deity in it, so
  resolution at call time needs no runtime generation.

A deity inherits its caller's harness, including that harness's ability to
restrict tools. Hence a **validation rule: a deity whose resolved harness cannot
enforce its tier is rejected.** It is checked where `harness:` is declared
([#93][i93]) and wherever a harness is resolved at run time: the launcher
([#97][i97]) and the bridge ([#96][i96]) refuse to start an orchestrator or an
executive on a harness the table below does not allow for its tier.

### Tier eligibility

- **Zeus (`tier: orchestrator`) and the executives (`tier: executive`) may only
  run on `claude`, `opencode` or `hermes`**, the harnesses that can restrict a
  deity to read + delegate.
- **`copilot`, `codex` and `grok` are limited to `tier: specialist`.** Copilot's
  `agent` tool reaches the built-in, shell-capable `explore` agent (#102 c1);
  Codex and Grok cannot restrict tools (#92 AC4).
- **Claude is partial.** The `Agent(<type>)` allowlist applies on the main
  thread only and binds every nested level (#92 c1, c7), so Zeus's rendered
  allowlist must name every deity reachable through `handoffs`, transitively,
  but a deity pinned to another harness
  ([amendment of 2026-12-04](#amendment-of-2026-12-04-cross-harness-routing)),
  and never a bare `Agent` (#92 c10). With that list, Zeus can skip a tier and
  call a specialist directly (#92 c9): under a Claude Zeus, the two-tier rule of
  ADR-0004 is a prompt rule, not a harness rule.

### Guarantee table

"Restrict tools to read + delegate" means that the harness itself removes write,
shell and other tools and limits delegation to named deities (#92's
definition). "Call `delegate` on long tasks" means the harness as the caller of
the bridge's MCP tool, on a task longer than its tool timeout (the spikes used
200 s to 600 s tasks). Verdicts are the spikes' own: PASS, FAIL and UNKNOWN as
the findings state them; PARTIAL, "yes by design" and "async only" are the
findings' own wording. A `#102` cite with no case id points to its section
"Updates for the ADR 0007 guarantee table (#91)", where the cell is recorded as
not tested. A `#95` cite points to the per-runtime files of the plugin, checked
with `grok inspect --json`
([known gap](../reference/plugin.md#known-gap-grok-loads-the-claude-code-agents)).

| Harness  | Launch a deity as a persona                                                                                                                                    | Restrict tools to read + delegate                                                                                | Call `delegate` on long tasks                                                                                                                                                                                               | Eligible tiers                      |
| -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------- |
| claude   | PASS: `--agent <plugin>:<slug>`, headless (#92 c1) and interactive (#102 i1)                                                                                   | PARTIAL: main thread only, and that list binds every nested level (#92 c1, c7, c9, c10)                          | PASS sync when interactive, auto-background after 120 s (#102 l1); headless needs progress (#102 p1; idle abort without it, #102 p0); FAIL when the caller timeout is shorter than the task (#102 l2); async PASS (#102 l4) | orchestrator, executive, specialist |
| copilot  | PASS: `--agent <plugin>:<slug>` with the Claude plugin (#92 p1)                                                                                                | FAIL: `agent` reaches the built-in `explore` agent, which has `bash` (#102 c1)                                   | PASS sync, held 217 s (#102 c3); upper limit UNKNOWN                                                                                                                                                                        | specialist                          |
| codex    | PASS: TUI (#102 x1) and `codex exec` (#102 x1e); persona through `model_instructions_file` (#92 AC4)                                                           | FAIL: reading needs the shell; no documented key removes `apply_patch` (#92 AC4)                                 | Async only: sync FAIL at about 60 s (#102 k3); async PASS (#102 k4)                                                                                                                                                         | specialist                          |
| opencode | PASS: `opencode run --agent <slug>` (#92 o1, x3)                                                                                                               | PASS: per-agent permissions; subagent allowlist enforced at every level (#92 o1, o2, o3)                         | UNKNOWN: not tested as a caller (#102)                                                                                                                                                                                      | orchestrator, executive, specialist |
| grok     | PASS: `grok --agent <file>` (#92 g1, g2); the plugin also lists every Claude Code agent, Zeus and the executives included, which Grok loads once trusted (#95) | FAIL: connected MCP servers add tools past the allowlist (#92 g1, g2); `spawn_subagent` scoping UNKNOWN (#92 g3) | UNKNOWN: not tested (#102)                                                                                                                                                                                                  | specialist                          |
| hermes   | Yes by design: `hermes -p <slug> chat`, help verified; live UNKNOWN (#92 AC4)                                                                                  | Yes by design: `toolsets: [orchestration, files]`; live UNKNOWN (#92 AC4)                                        | UNKNOWN: not tested (#102)                                                                                                                                                                                                  | orchestrator, executive, specialist |

Launch notes from the same findings, for the launcher and the adapters:

- **claude**: pass `--permission-mode` explicitly; an inherited mode opened a
  dialog after the first turn (#102 i1).
- **copilot**: launch with `--no-auto-update` and `COPILOT_AUTO_UPDATE=false`;
  without them it updated itself during #92.
- **codex**: the TUI needs a trusted checkout before its first launch (#92 x1,
  #102 x1).
- **opencode**: the TUI has no `--agent` flag, so the bridge uses
  `opencode run --agent` (#92 AC3); two-level delegation needs
  `experimental.subagent_depth` (#92 o2).
- **grok**: a missing `--agent` file is silently ignored and the default agent
  answers (#92 AC4); check that the file exists before launch.
- **hermes**: the eligibility rests on the toolsets ADR-0001 already relies on;
  the live check belongs to [#98][i98].

### Delegation

- **Same harness → native subagent.** No bridge, no new process.
- **Different harness → the `delegate()` MCP tool**, served by the bridge
  ([#96][i96]). The bridge resolves the deity's harness (its `harness:` field,
  else the caller's harness) and refuses an ineligible one.

The contract:

- **`delegate`** is synchronous. While it runs, it sends
  [`notifications/progress`][mcp-progress] for the caller's `progressToken`:
  Claude resets its idle timeout on progress and aborts a silent stdio call
  (#102 p0, p1). On [`notifications/cancelled`][mcp-cancel] it stops the deity
  (#102 l2, l3).
- **`delegate_start`** takes the same arguments and returns a job id at once;
  **`delegate_wait(job, timeout)`** blocks at most `timeout` seconds and returns
  `running` or the final outcome; **`delegate_cancel(job)`** stops the job.
- **A Codex caller is async only**: its synchronous calls die at about 60 s
  (#102 k3), while start + wait completed a 200 s task (#102 k4). A Claude
  interactive caller uses the synchronous call (#102 l1).
- The outcome is a verdict read from the result file, or an explicit error
  (`deadline_exceeded`, cancelled, failed launch, no verdict); never a silent
  success.

### Transport

- **Herdr Core (`hc`)**, which runs "programs and coding agents in terminals
  that stay alive" (`hc --help`). **One terminal per job**, named per job and
  addressed by what `hc run --json` returns, so a second delegation to the same
  deity never collides with the first (#102 k4 first attempt).
- **A handoff file in**, following section 1 of
  [`team/handoff-template.md`](../../team/handoff-template.md). **A result file
  out**, with exactly one verdict line from section 2 of the template:
  `# Verdict: PASS` or `# Verdict: FAIL`. The strict parser already rejected a
  free-form verdict (#92 AC3).
- **Never parse the screen.** The bridge may save it for diagnosis only. The
  completion signal is the result file, plus the process exit for headless
  runs, plus the deadline: `hc` status is only as good as each harness reports
  it (#92 AC3).
- **The Herdr scope is resolved explicitly** and recorded in the job, never
  inherited: Codex does not pass the caller's `HC_*` variables to MCP servers
  (#102 k3).
- **Not the Herdr TUI (`herdr agent start --kind`).** It needs a running TUI
  server and a `--pane`, plus a per-harness integration installed under the
  user's home directory; `hc` ran Codex and OpenCode with none (#92 AC3). This
  replaces the `herdr agent start` step drafted in [#96][i96].
- **[ACP][acp] (Agent Client Protocol) is a possible later transport.** The
  bridge keeps its transport behind a small interface so another backend can be
  added.

### Deadline

- Every delegation has a deadline measured on **`CLOCK_MONOTONIC`**, which
  counts host sleep. Never Python's `time.monotonic()` on macOS, which is
  `CLOCK_UPTIME_RAW` and would not have counted #92's 448 s sleep (#102 AC4).
- The deadline is checked **before** the verdict: a verdict written after it is
  reported as late, never as PASS.
- **Every subprocess has a timeout.**
- **An outer watchdog** runs in its own process: at the deadline plus a grace
  period it stops the deity's terminal and leaves a marker, so
  `deadline_exceeded` is reported even when the bridge itself was stalled
  (#102 d1).

### Model tier and capabilities

- The frontmatter carries an **abstract model tier** and **abstract
  capabilities** instead of Claude names (`model: opus`, `tools: [Task, Read]`)
  and Hermes names (`toolsets:`). `model: haiku` did not resolve in Copilot
  (#92 p1), and each harness names the same capability differently (#92 and
  #102, "Consequences for the next issues").
- **A repository config file maps them per harness**: the model for each tier,
  each capability to native tool names, and the launch command (the launch
  table). Its name and the tier names are set in [#93][i93], which proposes
  `agentheon.toml` and `deep | standard | fast`.

### Source of truth

- **`agents/<slug>/README.md` stays the only hand-edited source.** Generators
  derive the canonical plugin ([#94][i94]) and the per-runtime manifests and
  persona adapters ([#95][i95]).
- **The generated plugin is committed**, because marketplaces install from git.
  Every generated artifact gets a drift check ([#99][i99]).

### Hermes is one harness

- Hermes becomes one harness adapter among others ([#98][i98]). **It keeps the
  crons, the multiplex gateway (ADR-0005), Slack delivery (ADR-0006) and the
  Bitwarden secrets (ADR-0003).**
- ADR-0005 and ADR-0006 now apply to the Hermes harness. How a cron-owning
  deity behaves when it runs interactively in another harness is decided in
  [#98][i98].

### Amendment to ADR-0001

Zeus remains the sole orchestrator and entrypoint, and **still has no shell**.
The `delegate` tool lets Zeus, and every other caller, start a process through
Herdr, within three limits checked before any process starts (#92 AC3):

- only **roster slugs**;
- only **targets in the caller's `handoffs`** (for Zeus, transitively since the
  [amendment of 2026-12-04](#amendment-of-2026-12-04-cross-harness-routing));
- only **harnesses from the launch table**.

`delegate` never runs an arbitrary command, and Zeus never gets `hc`, a shell
or a write tool of its own.

### Amendment of 2026-12-04: cross-harness routing

With the bridge of [#96][i96] merged, no delegation could cross harnesses yet,
for three reasons: no deity declared `harness:`, so every target resolved to
its caller's harness; the bridge accepted only the caller's direct `handoffs`,
and the caller is fixed per server process (`AGENTHEON_CALLER`), so in a Claude
Zeus session an executive running as a native subagent called as `zeus` and
every specialist was refused; and the OpenCode personas denied the bridge's
tools. Four changes:

- **Zeus reaches its handoff closure through the bridge.** A caller of
  `tier: orchestrator` may delegate to every deity reachable through
  `handoffs`, transitively: the set its Claude allowlist is built from
  ([Tier eligibility](#tier-eligibility)). An executive keeps its direct
  `handoffs`. Every other guardrail stays: a roster slug, the `delegate`
  capability, a harness from the launch table, an eligible tier, a persona
  file, and a refusal before any process starts.
  **Why:** an MCP `tools/call` carries no subagent identity, and one bridge
  serves one session, so the bridge cannot tell Zeus from an executive running
  as Zeus's native subagent. Under one server per session the two-tier rule of
  [ADR-0004](0004-executive-tier.md) is a prompt rule for bridge calls, as
  [Tier eligibility](#tier-eligibility) already says of a Claude Zeus's native
  subagents.
- **A deity may be pinned to a harness, and Artemis is the first:**
  `harness: codex`. Artemis is a specialist, which Codex may host, and a
  testing gate whose verdict must cross harnesses intact.
- **A pinned deity is never a native subagent in another harness.** The
  generators leave a deity whose `harness:` differs from the harness being
  rendered out of that harness's native allowlists: the `Agent(...)` list of
  Claude Code and the `subagent` rules of OpenCode. Copilot, Codex and Grok host
  specialists only, which list no subagents. The prompt of a caller that
  delegates says to reach such a handoff through the `delegate` tool. Without
  this, Zeus's Claude allowlist, which names every reachable deity, would run a
  Codex-pinned Artemis as a native Claude subagent, never through the bridge.
- **The OpenCode personas of the deities that delegate allow the bridge's
  tools.** OpenCode names an MCP tool `<server>_<tool>` and matches it as a
  permission action, with `*` as its resource (OpenCode docs, "MCP servers" and
  "Permissions"; opencode 2.4.1 loads the rules, `opencode debug agents`). The
  personas allow `agentheon_delegate`, `agentheon_delegate_start`,
  `agentheon_delegate_wait` and `agentheon_delegate_cancel`: OpenCode's
  tool-call timeout as a caller is UNKNOWN (#102), so the asynchronous calls
  stay open to it. Claude Code keeps `mcp__agentheon__delegate` alone, since its
  synchronous call holds a long task (#102 l1).

What it costs and leaves open:

- ❌ Under an OpenCode Zeus too, the two-tier rule is a prompt rule for bridge
  calls: OpenCode scopes an MCP tool by name, not by target, and the bridge
  sees one caller per session. OpenCode still enforces the `subagent` rules on
  its native subagents.
- ↔️ A `delegate` call from a native subagent (an executive under Zeus) now
  passes the bridge as the session's caller; that the harness lets the nested
  call through is still to be verified live (Neutral, below).
- ↔️ On Hermes the pin changes nothing yet: the Hermes profiles render no
  `harness:`, and a Hermes Zeus delegates through its toolsets to every
  profile, Artemis included ([#98][i98]).

### Self-contained

Agentheon has **no dependency on another repository**: the bridge, the
generators, the launcher and the evals are written here. The language and
runtime of the bridge are left to [#96][i96], under this rule; the spike
prototype is a stdio MCP server that uses only Python's standard library.

We accept the extra moving parts, the uneven guarantees across harnesses and
the cost of a cross-harness hop, because they buy a pantheon that runs in the
harness each deity needs, with gate verdicts that cross harnesses intact and a
no-shell guarantee that is either enforced by the harness or refused.

## Consequences

### Positive

- ✅ A deity can run in Claude Code, Codex, GitHub Copilot, Grok Build, OpenCode
  or Hermes, and Zeus in Claude Code, OpenCode or Hermes.
- ✅ The no-shell guarantee of Zeus and the executives is enforced by the
  harness or the deity is rejected, never silently weaker.
- ✅ Gate verdicts cross harnesses as one strict PASS/FAIL line from a file,
  never from a screen.
- ✅ Long delegations work (600 s, #102 l1 and l4), and a stalled bridge reports
  `deadline_exceeded`, never PASS (#102 d1).
- ✅ Hermes keeps its crons, gateway, Slack delivery and secrets unchanged.
- ✅ `agents/` stays the single source of truth.

### Negative

Known gaps of a Claude Zeus, found by #102, each with the issue that owns the
follow-up:

- ❌ **No per-invocation spending cap for an interactive Claude Zeus.**
  `--max-budget-usd` "only works with --print" (`claude --help`, 2.1.331) and is
  silently accepted in an interactive session (#102 i1). Follow-up:
  [#97][i97] documents the gap or caps spending at the account.
- ❌ **`--setting-sources project` does not keep the user's own `CLAUDE.md`
  out**, and the instructions of a client-side MCP server also reached Zeus
  (#102 i1). Zeus is isolated by its tool allowlist, not by its context.
  Follow-up: [#97][i97] for the launch flags, [#94][i94] for the rendered
  allowlist.
- ❌ **`--strict-mcp-config` drops plugin MCP servers** (#102 m1), yet it is the
  only way to keep the user's own MCP servers out of a Claude Zeus. Follow-up:
  [#94][i94] ships the server in the plugin for Copilot and for humans, and
  [#97][i97] passes it again with `--mcp-config` and `--strict-mcp-config` for
  Claude, with Zeus's allowlist naming `mcp__<server>__delegate`.

Other costs:

- ❌ Copilot, Codex and Grok cannot host Zeus or an executive.
- ❌ Under a Claude Zeus, the two-tier rule of ADR-0004 is a prompt rule (#92
  c9). [#99][i99] covers it with routing evals.
- ❌ Claude cannot scope skills per agent: `skills:` only preloads (#92 AC2).
  Least privilege for skills is a session-level deny or OpenCode's `skill`
  permission; [#93][i93] and [#94][i94] own it.
- ❌ A cross-harness hop starts a process: one `hc` hop to OpenCode took 15.4 s
  end to end, against 3.6 s for one native Claude level (#92 x3, c9). The
  comparison is confounded (different models, headless start-up): read it as an
  order of magnitude only.
- ❌ The async contract costs model turns: twelve tool calls for a 600 s task
  (#102 l4).

### Neutral

UNKNOWNs that stay open, each with its owner:

- ↔️ The live tool name of a plugin-shipped MCP server in Claude (documented as
  `mcp__plugin_<plugin>_<server>__<tool>`, #102 AC7): [#94][i94].
- ↔️ `spawn_subagent` target scoping in Grok (#92 g3): [#95][i95].
- ↔️ OpenCode, Grok and Hermes as `delegate` callers (#102), and Copilot's
  tool-call timeout ceiling (#102 c3): [#96][i96] and [#99][i99]. OpenCode and
  Hermes may host Zeus, so their caller row must be verified before a Zeus
  there relies on `delegate`.
- ↔️ A `delegate` call from a nested subagent: every call in both spikes came
  from the main thread (#92 x3, #102 l1), yet an executive running as a native
  Claude subagent under Zeus is the expected caller for a Codex, Copilot or Grok
  specialist: [#96][i96] and [#99][i99]. Since the
  [amendment of 2026-12-04](#amendment-of-2026-12-04-cross-harness-routing),
  the bridge accepts such a call, made as the session's caller.
- ↔️ `codex exec` in an untrusted checkout (#102 x1e); trust gates are operator
  setup that the launcher checks up front: [#97][i97].
- ↔️ The live Hermes persona and toolset check (#92 AC4): [#98][i98].

Design notes:

- ↔️ A Codex caller needs per-server tool approval
  (`default_tools_approval_mode`) and the Herdr scope passed in the server's
  `env` (#102 k2, k4): [#95][i95] and [#96][i96].
- ↔️ A sleeping laptop stretches every delegation; whether to hold a power
  assertion during one is a launcher decision ([#97][i97]).
- ↔️ ACP can replace `hc` later behind the bridge's transport interface without
  changing this decision.

## References

- [ADR-0001: Zeus as the Sole Orchestrator](0001-zeus-as-sole-orchestrator.md) —
  amended by this ADR (`delegate` through Herdr)
- [ADR-0003: Manage Provider API Keys with an External Secret Source](0003-secret-management.md)
  — Bitwarden secrets, kept on Hermes
- [ADR-0004: Executive Tier](0004-executive-tier.md) — the tiers the guarantee
  table gates
- [ADR-0005: One Multiplex Gateway on the Default Profile](0005-multiplex-cron-gateway.md)
  — now scoped to the Hermes harness
- [ADR-0006: Zeus as the Sole Outbound Messenger](0006-zeus-as-sole-messenger.md)
  — now scoped to the Hermes harness
- [Spike #92 findings][f92] — sections "Guarantee table for ADR 0007 (#91)",
  "What an unset `harness:` should resolve to" and "Which Herdr surface the
  `delegate()` bridge (#96) should target"
- [Spike #102 findings][f102] — sections "Updates for the ADR 0007 guarantee
  table (#91)" and "Consequences for the next issues"
- [#101][pr101] — the spike branch, kept open as evidence and not merged
- [#90][i90] — epic: migrate to Herdr with harness-agnostic deities; follow-ups
  [#93][i93] to [#100][i100]
- [`team/handoff-template.md`](../../team/handoff-template.md) — section 1 (work
  handoff) in, section 2 (verdict) out
- [`agents/zeus/README.md`](../../agents/zeus/README.md) — Zeus's Hermes
  toolsets (`orchestration`, `files`)
- [Herdr](https://herdr.dev) — herdr 0.9.5 and Herdr Core (`hc`) 0.1.22 as
  tested
- Model Context Protocol, 2025-06-18: [progress][mcp-progress] and
  [cancellation][mcp-cancel]
- [Agent Client Protocol (ACP)][acp] — a possible later transport

[f92]: https://github.com/nlamirault/agentheon/blob/d356aff5595ef5396533886f5c1266a761efa6c5/spike/92-cross-harness/FINDINGS.md
[f102]: https://github.com/nlamirault/agentheon/blob/d356aff5595ef5396533886f5c1266a761efa6c5/spike/102-interactive-long/FINDINGS.md
[pr101]: https://github.com/nlamirault/agentheon/pull/101
[i90]: https://github.com/nlamirault/agentheon/issues/90
[i92]: https://github.com/nlamirault/agentheon/issues/92
[i93]: https://github.com/nlamirault/agentheon/issues/93
[i94]: https://github.com/nlamirault/agentheon/issues/94
[i95]: https://github.com/nlamirault/agentheon/issues/95
[i96]: https://github.com/nlamirault/agentheon/issues/96
[i97]: https://github.com/nlamirault/agentheon/issues/97
[i98]: https://github.com/nlamirault/agentheon/issues/98
[i99]: https://github.com/nlamirault/agentheon/issues/99
[i100]: https://github.com/nlamirault/agentheon/issues/100
[i102]: https://github.com/nlamirault/agentheon/issues/102
[mcp-progress]: https://modelcontextprotocol.io/specification/2025-06-18/basic/utilities/progress
[mcp-cancel]: https://modelcontextprotocol.io/specification/2025-06-18/basic/utilities/cancellation
[acp]: https://agentclientprotocol.com/
