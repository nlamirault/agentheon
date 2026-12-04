#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# test-launch.sh — check hack/launch.sh (#97) with --dry-run only: the argv and
# environment it builds for every harness, and every refusal. It starts
# nothing, needs no harness CLI and no Herdr: each case runs with a PATH that
# holds bash, jq and git only, a scratch HOME and a fixed Herdr Core scope, so
# the result is the same on any host and in CI.
#
# Usage: hack/test-launch.sh
# Exit: 0 every case passed, 1 one or more failed.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LAUNCH="${ROOT}/hack/launch.sh"

tmp="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -r "$tmp"' EXIT

# A PATH with no harness CLI, no herdr-app, no hc and no agentheon-bridge.
mkdir -p "${tmp}/bin" "${tmp}/home"
ln -s "$BASH" "${tmp}/bin/bash"
for tool in jq git; do
  where="$(command -v "$tool")" || { echo "🔴 ${tool} is required to run these tests"; exit 1; }
  ln -s "$where" "${tmp}/bin/${tool}"
done
test_path="${tmp}/bin:/usr/bin:/bin"
readonly SCOPE="agentheon-test"

# A repository to make worktrees of, with one worktree already there.
repo="${tmp}/work/demo"
mkdir -p "$repo"
git_q() { git -c user.name=test -c user.email=test@example.com -c commit.gpgsign=false "$@" >/dev/null 2>&1; }
git_q -C "$repo" init -b main
git_q -C "$repo" commit --allow-empty -m init
git_q -C "$repo" worktree add -b feat/existing "${tmp}/work/demo.feat-existing"

failures=0 cases=0 current="" out="" got=0

fail() { echo "🔴 ${current}: $*"; failures=$((failures + 1)); }

# expect NAME EXIT [VAR=VALUE...] -- ARG... -> run the launcher with ARGs from
# the repository and compare its exit code; VAR=VALUE pairs are added to its
# environment. The output stays in $out for has and lacks.
expect() {
  local want="$2" vars=()
  current="$1"
  shift 2
  while [[ $# -gt 0 && "$1" != "--" ]]; do vars+=("$1"); shift; done
  shift
  cases=$((cases + 1))
  set +e
  out="$(cd "$repo" && env -i HOME="${tmp}/home" PATH="$test_path" \
    HC_SESSION="$SCOPE" HC_TERMINAL_ID=t999 "${vars[@]}" "$@" 2>&1)"
  got=$?
  set -e
  [[ "$got" -eq "$want" ]] || fail "exit ${got}, want ${want}"$'\n'"${out}"
}

has() { grep -Fq -- "$1" <<<"$out" || fail "no '$1' in:"$'\n'"${out}"; }
lacks() { ! grep -Fq -- "$1" <<<"$out" || fail "unexpected '$1' in:"$'\n'"${out}"; }

# --- up: Zeus on each harness ---------------------------------------------------

expect "up claude" 0 -- "$LAUNCH" up --harness claude --dry-run
has "agentheon:zeus"
has "--plugin-dir"
has "--permission-mode"
has "manual"
has "--strict-mcp-config"
has '"mcpServers":{"agentheon":{"command":"agentheon-bridge","args":["serve","--root"'
has '"AGENTHEON_CALLER":"zeus","AGENTHEON_HARNESS":"claude","HC_SESSION":"agentheon-test"'
has "space     agentheon (new), tab zeus-claude (new)"
has "herdr-app do space.new"
has "a live run would refuse: agentheon-bridge is not on PATH"
has "a live run would refuse: the claude CLI (claude) is not on PATH"
has "a live run would refuse: herdr-app is not on PATH"
lacks "t999"

expect "up claude, permission mode" 0 -- "$LAUNCH" up --harness claude --permission-mode plan --dry-run
has "  plan"
lacks "  manual"

expect "up opencode" 0 -- "$LAUNCH" up --harness opencode --dry-run
has "interactive in agentheon.toml"
has "--standalone"
has "OPENCODE_CONFIG_DIR="
has '"mcp":{"servers":{"agentheon":{"type":"local","command":["agentheon-bridge","serve","--root"'
has '"AGENTHEON_HARNESS":"opencode"'
lacks "gap: OpenCode"
lacks "t999"

expect "up hermes" 0 -- "$LAUNCH" up --harness hermes --dry-run
has "zeus (tier orchestrator"
has "  chat"
has "gap: Hermes takes MCP servers from a profile's config only"
has "the Hermes profile zeus is not installed"

expect "up, default harness" 0 -- "$LAUNCH" up --dry-run
has "harness   hermes"

for h in codex copilot grok; do
  expect "up ${h} refused" 1 -- "$LAUNCH" up --harness "$h" --dry-run
  has "refused: zeus has tier orchestrator, and ${h} may host only: specialist"
  has "harnesses for tier orchestrator: claude opencode hermes"
done

expect "up, unknown harness" 1 -- "$LAUNCH" up --harness nope --dry-run
has "unknown harness 'nope'"

expect "up, no Herdr Core scope" 0 HC_SESSION= -- "$LAUNCH" up --harness claude --dry-run
has "no Herdr Core socket: HC_SOCKET is not set"
lacks '"HC_SESSION"'

expect "up, HC_SESSION only" 0 -- "$LAUNCH" up --harness claude --dry-run
has "no Herdr Core socket: HC_SOCKET is not set"

expect "up, HC_SOCKET only" 0 HC_SESSION= HC_SOCKET=/run/hc.sock -- "$LAUNCH" up --harness claude --dry-run
has '"HC_SOCKET":"/run/hc.sock"'
has "no Herdr Core listens at HC_SOCKET=/run/hc.sock"
lacks "no Herdr Core socket"

expect "up, first message" 0 -- "$LAUNCH" up --harness claude --no-focus --dry-run -- Route this task
has '"focus":false,"task":"Route this task"'

expect "up, --agent refused" 1 -- "$LAUNCH" up --agent artemis --dry-run
has "--agent is an option of task only"

expect "agentheon.sh up, no secrets" 0 -- "${ROOT}/agentheon.sh" up --harness claude --dry-run
has "dry run: nothing is created or started"

# --- task: a deity in a worktree -------------------------------------------------

expect "task codex" 0 -- "$LAUNCH" task feat/demo --harness codex --agent artemis --dry-run
has "--no-daemon"
has "model_instructions_file=${ROOT}/plugins/agentheon/codex/artemis.md"
has "gpt-6.2-sol"
has "worktree add -b feat/demo ${tmp}/work/demo.feat-demo HEAD"
has "space     feat/demo (new), tab artemis-codex (new)"
has "Codex has not trusted ${repo}"
lacks "--mcp-config"
lacks "OPENCODE_CONFIG_CONTENT"

# With no --harness, the deity's own `harness:` applies: Artemis is pinned to codex.
expect "task, pinned harness" 0 -- "$LAUNCH" task feat/demo --agent artemis --dry-run
has "harness   codex"
has "tab artemis-codex (new)"

mkdir -p "${tmp}/codex"
printf '[projects."%s"]\ntrust_level = "trusted"\n' "$repo" >"${tmp}/codex/config.toml"
expect "task codex, trusted checkout" 0 CODEX_HOME="${tmp}/codex" -- "$LAUNCH" task feat/demo --harness codex --agent artemis --dry-run
lacks "Codex has not trusted"

expect "task copilot" 0 -- "$LAUNCH" task feat/demo --harness copilot --agent artemis --dry-run
has "agentheon:artemis"
has "--no-auto-update"
has "COPILOT_AUTO_UPDATE=false"
has "COPILOT_PLUGIN_DIR_ONLY=true"
has "--plugin-dir"

expect "task grok" 0 -- "$LAUNCH" task feat/demo --harness grok --agent artemis --dry-run
has "${ROOT}/plugins/agentheon/grok/artemis.md"

expect "task claude specialist" 0 -- "$LAUNCH" task feat/demo --harness claude --agent artemis --dry-run
has "agentheon:artemis"
lacks "--mcp-config"

expect "task claude executive" 0 -- "$LAUNCH" task feat/demo --harness claude --agent hyperion --dry-run
has '"AGENTHEON_CALLER":"hyperion"'

expect "task grok executive refused" 1 -- "$LAUNCH" task feat/demo --harness grok --agent hyperion --dry-run
has "refused: hyperion has tier executive"

expect "task opencode specialist refused" 1 -- "$LAUNCH" task feat/demo --harness opencode --agent artemis --dry-run
has "names no deity"

expect "task opencode zeus" 0 -- "$LAUNCH" task feat/demo --harness opencode --dry-run
has "tab zeus-opencode"

expect "task, existing worktree" 0 -- "$LAUNCH" task feat/existing --harness claude --agent artemis --dry-run
has "worktree  reuse ${tmp}/work/demo.feat-existing"

expect "task, existing worktree elsewhere" 1 -- "$LAUNCH" task feat/existing --path "${tmp}/other" --dry-run
has "already checked out"

expect "task, unknown deity" 1 -- "$LAUNCH" task feat/demo --agent nobody --dry-run
has "unknown deity 'nobody'"

expect "task, invalid branch" 1 -- "$LAUNCH" task "bad..branch" --dry-run
has "invalid branch name"

expect "task, unknown base" 1 -- "$LAUNCH" task feat/demo --base no-such-ref --dry-run
has "unknown --base"

expect "task, no branch" 1 -- "$LAUNCH" task --dry-run
has "task needs a branch"

expect "task, --dir refused" 1 -- "$LAUNCH" task feat/demo --dir /tmp --dry-run
has "--dir is an option of up only"

expect "task, not a repository" 1 -- "$LAUNCH" task feat/demo --repo "${tmp}/home" --dry-run
has "not a git work tree"

# --- refusals that need another agentheon.toml ---------------------------------------

toml="${tmp}/agentheon.toml"
sed 's#^persona = "plugins/agentheon/grok/{slug}.md"#persona = "plugins/agentheon/grok-missing/{slug}.md"#' \
  "${ROOT}/agentheon.toml" >"$toml"
expect "missing persona" 1 AGENTHEON_TOML="$toml" -- "$LAUNCH" task feat/demo --harness grok --agent artemis --dry-run
has "no grok persona for artemis: plugins/agentheon/grok-missing/artemis.md is missing"

sed 's#^launch = \["claude", "--agent", "{plugin}:{slug}"\]#launch = ["claude", "--agent", "{nope}"]#' \
  "${ROOT}/agentheon.toml" >"$toml"
expect "unknown placeholder" 1 AGENTHEON_TOML="$toml" -- "$LAUNCH" up --harness claude --dry-run
has "uses {nope}, which the launcher cannot fill"

# --- live runs against stubs: the Herdr scope check and the Herdr command -------------
# Stubs stand in for herdr-app, hc, claude and agentheon-bridge; herdr-app
# records each `do` call instead of opening anything. The fixtures put t2 in
# the window's space "Work", tab "1": a core that labels its own t2 otherwise
# is another core, whose terminals are numbered on their own.

stubs="${tmp}/stubs"
mkdir -p "$stubs"
calls="${tmp}/herdr-calls"
cat >"${stubs}/herdr-app" <<'STUB'
#!/usr/bin/env bash
case "$1" in
  ls) cat "$WINDOW_FIXTURE" ;;
  do) printf '%s\n' "$*" >>"$HERDR_CALLS"; echo '{"pane":"p9","terminal":"t9"}' ;;
  *) exit 2 ;;
esac
STUB
cat >"${stubs}/hc" <<'STUB'
#!/usr/bin/env bash
[[ "$1" == ls ]] && cat "$HC_FIXTURE"
STUB
printf '#!/usr/bin/env bash\nexit 0\n' >"${stubs}/claude"
cp "${stubs}/claude" "${stubs}/agentheon-bridge"
chmod +x "${stubs}"/*

printf '%s' '{"spaces":[{"id":"sp1","name":"Work","machine":null,"tabs":[{"id":"tb1","name":"1","terminals":[{"terminal":"t2"}]}]}]}' >"${tmp}/window.json"
printf '%s' '{"spaces":[{"id":"sp2","name":"agentheon","machine":null,"tabs":[{"id":"tb2","name":"zeus-claude","terminals":[{"terminal":"t2"}]}]}]}' >"${tmp}/window-zeus.json"
printf '%s' '{"terminals":[{"address":"t2","where":"Work / 1"}]}' >"${tmp}/hc-same.json"
printf '%s' '{"terminals":[{"address":"t2","where":"divona-agent / 1"}]}' >"${tmp}/hc-other.json"
printf '%s' '{"terminals":[{"address":"t2","where":"agentheon / zeus-claude"}]}' >"${tmp}/hc-zeus.json"

# A live socket for HC_SOCKET, which the launcher tests with -S.
socket="${tmp}/hc.sock"
if command -v python3 >/dev/null 2>&1 \
  && python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$socket" 2>/dev/null; then
  live=(PATH="${stubs}:${test_path}" HC_SOCKET="$socket" HERDR_CALLS="$calls")

  : >"$calls"
  expect "live up, another core" 1 "${live[@]}" WINDOW_FIXTURE="${tmp}/window.json" HC_FIXTURE="${tmp}/hc-other.json" \
    -- "$LAUNCH" up --harness claude
  has "is not the core the window shows"
  has "refused: nothing was created or started"
  [[ ! -s "$calls" ]] || fail "herdr-app do ran: $(cat "$calls")"

  : >"$calls"
  expect "live up, the window's core" 0 "${live[@]}" WINDOW_FIXTURE="${tmp}/window.json" HC_FIXTURE="${tmp}/hc-same.json" \
    -- "$LAUNCH" up --harness claude
  has "zeus started in claude: space agentheon, tab zeus-claude, terminal t9"
  grep -Fq 'do space.new {"name":"agentheon"' "$calls" || fail "no space.new call: $(cat "$calls")"
  grep -Fq '"--strict-mcp-config"' "$calls" || fail "no --strict-mcp-config in the argv: $(cat "$calls")"

  : >"$calls"
  expect "live up, Zeus already there" 0 "${live[@]}" WINDOW_FIXTURE="${tmp}/window-zeus.json" HC_FIXTURE="${tmp}/hc-zeus.json" \
    -- "$LAUNCH" up --harness claude
  has "zeus already has tab zeus-claude in space agentheon (terminal t2): nothing started"
  grep -Fq 'do tab.select' "$calls" || fail "the tab was not shown: $(cat "$calls")"
  ! grep -Fq 'space.new' "$calls" || fail "a second session was started: $(cat "$calls")"
else
  echo "🟠 python3 cannot make a Unix socket here: live cases skipped"
fi

echo
if [[ "$failures" -gt 0 ]]; then
  echo "🔴 ${failures} failure(s) in ${cases} cases"
  exit 1
fi
echo "🟢 ${cases} cases passed"
