#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# launch.sh — start a deity of the pantheon in a Herdr App space (ADR-0007,
# issue #97). Two commands:
#
#   up    start the orchestrator, Zeus, in the space "agentheon": created on
#         first use, reused after, one tab per deity and harness.
#   task  create a git worktree for a branch, open a space of its own on it and
#         start Zeus or the chosen deity there: one space per task.
#
# Each launch is built from agentheon.toml only: the argv (`interactive` where
# the harness's `launch` is headless, else `launch`), `launch_env`,
# `persona_env`, `persona`, the root `plugin` and the model of the deity's
# tier, with {plugin}, {slug}, {persona}, {model} and {root} filled. On top of
# it come the launch notes of ADR-0007, per harness:
#
#   claude    --plugin-dir <checkout>/plugins/<plugin> and an explicit
#             --permission-mode; a deity with the delegate capability gets the
#             delegate() server with --mcp-config and --strict-mcp-config
#   copilot   --plugin-dir and COPILOT_PLUGIN_DIR_ONLY=true, beside the
#             --no-auto-update and COPILOT_AUTO_UPDATE=false of the toml
#   codex     --no-daemon, so its commands run inside Herdr Core; the folder
#             must be trusted already, the launcher never trusts it
#   opencode  --standalone, for the same reason; the delegate() server through
#             OPENCODE_CONFIG_CONTENT
#   grok      the persona file must exist: Grok ignores a missing one
#
# Nothing is created or started before every check passes. Refused at once: an
# unknown deity or harness, a tier the harness may not host (eligible_tiers), a
# missing persona or plugin. Refused at run time: a missing harness CLI, Herdr
# App window, hc, agentheon-bridge or Herdr Core scope, an untrusted folder for
# Codex, a Hermes profile that is not installed. --dry-run prints the argv, the
# environment and the Herdr command instead, and reports the run-time checks as
# warnings, so it needs no harness CLI.
#
# The Herdr App runs the deity: `herdr-app do space.new` or `tab.new`, with the
# argv as `env KEY=VALUE ... <harness> ...`, like the bridge. The terminal
# belongs to the window, not to the shell that ran this script. hc is only
# asked which terminals its scope holds; ordinary hc commands wake a stopped
# core, so the window is probed first, and only with `herdr-app ls`.
#
# Usage:
#   hack/launch.sh up   [--harness H] [--dir DIR] [OPTIONS] [-- MESSAGE]
#   hack/launch.sh task BRANCH [--harness H] [--agent SLUG] [--repo DIR]
#                       [--base REF] [--path DIR] [OPTIONS] [-- MESSAGE]
#   hack/launch.sh --help
#
# ./agentheon.sh up|task ... runs this script; neither command needs secrets.

# --- setup ----------------------------------------------------------------

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AGENTS_DIR="${ROOT}/agents"
# shellcheck source=hack/lib-frontmatter.sh
. "${ROOT}/hack/lib-frontmatter.sh"

# The delegate() MCP server: a deity with the delegate capability calls
# mcp__agentheon__delegate (DELEGATE_SERVER in hack/gen-plugin.sh, #96).
readonly DELEGATE_SERVER="agentheon"
readonly BRIDGE="agentheon-bridge"
readonly DEFAULT_SPACE="agentheon"
# An inherited mode opened a dialog after Zeus's first turn (#102 i1).
readonly DEFAULT_PERMISSION_MODE="manual"

OK="🟢"; INFO="🔵"; WARN="🟠"; KO="🔴"

# bash 5.2 replaces & in a ${var//pattern/replacement} replacement with the
# match; a path holding & must stay as it is.
shopt -u patsub_replacement 2>/dev/null || true

usage() {
  local fd=1
  [[ "${1:-0}" -ne 0 ]] && fd=2
  cat >&"$fd" <<'EOF'
launch.sh — start a deity of the pantheon in a Herdr App space (ADR-0007).

Usage:
  hack/launch.sh up   [--harness H] [--dir DIR] [OPTIONS] [-- MESSAGE]
  hack/launch.sh task BRANCH [--harness H] [--agent SLUG] [--repo DIR]
                      [--base REF] [--path DIR] [OPTIONS] [-- MESSAGE]
  hack/launch.sh --help

Commands:
  up     Start the orchestrator (Zeus) in the Herdr space "agentheon", in a tab
         named <slug>-<harness>. A second run focuses that tab instead of
         starting another session.
  task   Create a git worktree for BRANCH next to the repository's main
         checkout (<repo>.<branch>, "/" as "-"), or reuse the one that has
         BRANCH, then start Zeus or --agent SLUG in a Herdr space named BRANCH.

Options:
  --harness H        Harness: an id of agentheon.toml. Default: the deity's
                     `harness:`, else `default_harness`.
  --agent SLUG       (task) Deity to start. Default: the orchestrator.
  --dir DIR          (up) Folder Zeus starts in. Default: the current one.
  --repo DIR         (task) Repository of the worktree. Default: the current
                     folder's.
  --base REF         (task) Start point of a new branch. Default: HEAD.
  --path DIR         (task) Worktree path, for a branch with no worktree yet.
  --space NAME       Herdr space. Default: "agentheon" (up), BRANCH (task).
  --permission-mode M
                     Claude Code permission mode, passed explicitly.
                     Default: manual.
  --no-focus         Create the space or tab without showing it.
  -n, --dry-run      Print the argv, the environment and the Herdr command;
                     create and start nothing. Run-time checks become
                     warnings.
  -h, --help         This help.
  -- MESSAGE         First message, typed in by Herdr once the session is
                     ready. The session stays interactive.

Refused before anything starts: an unknown deity or harness, a tier the
harness may not host (eligible_tiers: Zeus and the executives only on claude,
opencode or hermes), a missing persona or plugin, and, at run time, a missing
harness CLI, Herdr App window, hc, agentheon-bridge (make bridge-install) or
Herdr Core scope (HC_SESSION or HC_SOCKET), an untrusted folder for Codex, or a
Hermes profile that is not installed.

Needs Bash 4.4 or later, jq, and git for task. No secrets.
EOF
  exit "${1:-0}"
}

die() { printf '%s %s\n' "$KO" "$*" >&2; exit 1; }
warn() { printf '%s %s\n' "$WARN" "$*" >&2; }

# in_list VALUE ITEM... -> success if VALUE is one of the ITEMs.
in_list() {
  local want="$1" item
  shift
  for item in "$@"; do [[ "$item" == "$want" ]] && return 0; done
  return 1
}

# shq WORD -> WORD as shell input: bare when it is safe, else single-quoted.
shq() {
  if [[ "$1" =~ ^[A-Za-z0-9_@%+=:,./-]+$ ]]; then
    printf '%s' "$1"
  else
    printf "'%s'" "${1//\'/\'\\\'\'}"
  fi
}

# json_array ITEM... -> the ITEMs as a JSON array of strings.
json_array() { printf '%s\0' "$@" | jq -cRs 'split("\u0000") | .[:-1]'; }

((BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4))) \
  || die "bash 4.4 or later is required (this is ${BASH_VERSION})"

# --- arguments --------------------------------------------------------------

action="${1:-}"
case "$action" in
  up|task) shift ;;
  -h|--help|help) usage 0 ;;
  "") usage 1 ;;
  *) printf '%s unknown command: %s\n' "$KO" "$action" >&2; usage 1 ;;
esac

harness="" slug="" folder="" repo="" base="HEAD" base_set=0 wt_path=""
space="" permission_mode="$DEFAULT_PERMISSION_MODE" focus=true dry_run=0
message="" branch=""

if [[ "$action" == task ]]; then
  [[ $# -gt 0 && "$1" != -* ]] || die "task needs a branch: hack/launch.sh task BRANCH [options]"
  branch="$1"
  shift
fi

# need OPTION ARGC -> refuse OPTION when no value follows it.
need() { [[ "$2" -ge 2 ]] || die "$1 needs a value"; }
# only COMMAND OPTION -> refuse OPTION outside COMMAND.
only() { [[ "$action" == "$1" ]] || die "$2 is an option of $1 only (see --help)"; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --harness) need "$1" $#; harness="$2"; shift 2 ;;
    --agent) only task "$1"; need "$1" $#; slug="$2"; shift 2 ;;
    --dir) only up "$1"; need "$1" $#; folder="$2"; shift 2 ;;
    --repo) only task "$1"; need "$1" $#; repo="$2"; shift 2 ;;
    --base) only task "$1"; need "$1" $#; base="$2"; base_set=1; shift 2 ;;
    --path) only task "$1"; need "$1" $#; wt_path="$2"; shift 2 ;;
    --space) need "$1" $#; space="$2"; shift 2 ;;
    --permission-mode) need "$1" $#; permission_mode="$2"; shift 2 ;;
    --no-focus) focus=false; shift ;;
    -n|--dry-run) dry_run=1; shift ;;
    -h|--help) usage 0 ;;
    --) shift; message="$*"; break ;;
    *) die "unknown argument: $1 (see --help)" ;;
  esac
done

[[ -n "$permission_mode" ]] || die "--permission-mode needs a value"

# --- static checks: refused whatever the host ---------------------------------

TOML="$(agentheon_toml)"
[[ -f "$TOML" ]] || die "${TOML} not found: it holds the launch table (ADR-0007)"
command -v jq >/dev/null 2>&1 || die "jq is required: it writes the JSON the harness and Herdr read"

roster() {
  local f
  for f in "${AGENTS_DIR}"/*/README.md; do basename "$(dirname "$f")"; done
}

# orchestrator_slug -> the slug of the deity with tier: orchestrator.
orchestrator_slug() {
  local f
  for f in "${AGENTS_DIR}"/*/README.md; do
    if [[ "$(fm_scalar "$f" tier)" == orchestrator ]]; then
      basename "$(dirname "$f")"
      return 0
    fi
  done
  return 1
}

if [[ -z "$slug" ]]; then
  slug="$(orchestrator_slug)" || die "no deity has tier: orchestrator under agents/"
fi
deity_file="${AGENTS_DIR}/${slug}/README.md"
[[ "$slug" =~ ^[a-z0-9-]+$ && -f "$deity_file" ]] \
  || die "unknown deity '${slug}': not a roster slug. Known: $(roster | paste -sd ' ' -)"

tier="$(fm_scalar "$deity_file" tier)"
tier="${tier:-specialist}"
model_tier="$(fm_scalar "$deity_file" model)"
mapfile -t capabilities < <(fm_list "$deity_file" capabilities)

mapfile -t harness_list < <(harness_ids)
[[ -n "$harness" ]] || harness="$(fm_scalar "$deity_file" harness)"
[[ -n "$harness" ]] || harness="$(toml_values "" default_harness)"
in_list "$harness" "${harness_list[@]}" \
  || die "unknown harness '${harness}': agentheon.toml has ${harness_list[*]}"

# eligible_harnesses TIER -> the harnesses that may host TIER, space-separated.
eligible_harnesses() {
  local h out=() tiers=()
  for h in "${harness_list[@]}"; do
    mapfile -t tiers < <(toml_values "harness.${h}" eligible_tiers)
    if in_list "$1" "${tiers[@]}"; then out+=("$h"); fi
  done
  printf '%s' "${out[*]}"
}

mapfile -t eligible < <(toml_values "harness.${harness}" eligible_tiers)
in_list "$tier" "${eligible[@]}" \
  || die "refused: ${slug} has tier ${tier}, and ${harness} may host only: ${eligible[*]:-no tier} (eligible_tiers, ADR-0007). Zeus and the executives need a harness that restricts them to read + delegate; harnesses for tier ${tier}: $(eligible_harnesses "$tier")"

plugin="$(toml_values "" plugin)"
plugin_dir="${ROOT}/plugins/${plugin}"
persona_tmpl="$(toml_values "harness.${harness}" persona)"
persona=""
[[ -n "$persona_tmpl" ]] && persona="${ROOT}/${persona_tmpl//\{slug\}/$slug}"
model="$(harness_model "$harness" "$model_tier")"

# fill TEMPLATE -> TEMPLATE with {plugin}, {slug}, {persona}, {model} and
# {root} filled. Refuses a placeholder it does not know or cannot fill.
fill() {
  local s="$1" p
  while IFS= read -r p; do
    case "$p" in
      "") ;;
      slug|root) ;;
      plugin) [[ -n "$plugin" ]] || die "agentheon.toml has no root plugin, which {plugin} needs" ;;
      persona) [[ -n "$persona" ]] || die "[harness.${harness}] uses {persona} but sets no persona" ;;
      model) [[ -n "$model" ]] || die "refused: [harness.${harness}.models] has no model for ${slug}'s model tier '${model_tier}'" ;;
      *) die "[harness.${harness}] uses {${p}}, which the launcher cannot fill: it fills {plugin}, {slug}, {persona}, {model} and {root}" ;;
    esac
  done < <(grep -o '{[A-Za-z_]*}' <<<"$s" | tr -d '{}' | sort -u)
  s="${s//\{plugin\}/$plugin}"
  s="${s//\{slug\}/$slug}"
  s="${s//\{persona\}/$persona}"
  s="${s//\{model\}/$model}"
  s="${s//\{root\}/$ROOT}"
  printf '%s' "$s"
}

# The session's argv: `interactive` where the harness's `launch` is headless
# (codex exec, opencode run), else `launch`.
argv_key="interactive"
mapfile -t template < <(toml_values "harness.${harness}" interactive)
if [[ ${#template[@]} -eq 0 ]]; then
  argv_key="launch"
  mapfile -t template < <(toml_values "harness.${harness}" launch)
fi
[[ ${#template[@]} -gt 0 ]] || die "[harness.${harness}] has no launch command in agentheon.toml"

# An argv that names no deity starts the harness's default agent, which
# hack/gen-manifests.sh sets to the orchestrator (OpenCode's TUI has no --agent
# flag, #92 AC3).
names_deity=0
for arg in "${template[@]}"; do
  [[ "$arg" == *"{slug}"* || "$arg" == *"{persona}"* ]] && names_deity=1
done
if [[ "$names_deity" -eq 0 && "$tier" != orchestrator ]]; then
  die "refused: the ${harness} session (${argv_key} in agentheon.toml) names no deity and starts its default agent, the orchestrator; ${slug} reaches ${harness} through the bridge's delegate()"
fi

cmd=()
for arg in "${template[@]}"; do
  value="$(fill "$arg")"
  cmd+=("$value")
done

env_pairs=()
while IFS= read -r pair; do
  [[ -n "$pair" ]] || continue
  value="$(fill "$pair")"
  [[ "$value" =~ ^[A-Za-z_][A-Za-z0-9_]*= ]] \
    || die "[harness.${harness}] has an environment entry that is not KEY=VALUE: ${pair}"
  env_pairs+=("$value")
done < <(toml_values "harness.${harness}" launch_env; toml_values "harness.${harness}" persona_env)

# add_env KEY=VALUE -> set KEY unless the toml already sets it.
add_env() {
  local pair
  for pair in "${env_pairs[@]}"; do
    [[ "${pair%%=*}" == "${1%%=*}" ]] && return 0
  done
  env_pairs+=("$1")
}

# has_arg ARG -> success if the harness argv already holds ARG.
has_arg() { in_list "$1" "${cmd[@]}"; }

# Persona and plugin: rendered by `make plugin`. Grok would start its default
# agent on a missing --agent file without a word (#92 AC4).
if [[ -n "$persona" && ! -f "$persona" ]]; then
  die "refused: no ${harness} persona for ${slug}: ${persona#"${ROOT}"/} is missing. Run make plugin (hack/gen-plugin.sh, hack/gen-manifests.sh)"
fi
case "$harness" in
  claude)
    [[ -f "${plugin_dir}/.claude-plugin/plugin.json" ]] \
      || die "refused: the ${plugin} plugin is not rendered for Claude Code (${plugin_dir#"${ROOT}"/}/.claude-plugin/plugin.json). Run make plugin" ;;
  copilot)
    [[ -f "${plugin_dir}/plugin.json" ]] \
      || die "refused: the ${plugin} plugin is not rendered (${plugin_dir#"${ROOT}"/}/plugin.json). Run make plugin" ;;
esac

# Launch notes of ADR-0007, per harness.
extra=()
case "$harness" in
  claude)
    # The plugin comes from this checkout for the session only, so no install
    # is needed and the persona matches agents/ (#102 i1 ran it this way).
    has_arg --plugin-dir || extra+=(--plugin-dir "$plugin_dir")
    has_arg --permission-mode || extra+=(--permission-mode "$permission_mode")
    ;;
  copilot)
    # COPILOT_PLUGIN_DIR_ONLY turns off plugin discovery: only --plugin-dir
    # loads (`copilot help environment`, 1.0.118). That also loads the
    # plugin's mcp.json, whose server refuses every call from a specialist
    # (docs/reference/bridge.md, Plugin MCP entry).
    has_arg --plugin-dir || extra+=(--plugin-dir "$plugin_dir")
    has_arg --no-auto-update || extra+=(--no-auto-update)
    add_env COPILOT_AUTO_UPDATE=false
    add_env COPILOT_PLUGIN_DIR_ONLY=true
    ;;
  codex)
    # A top-level option: `codex exec --no-daemon` is refused, `codex
    # --no-daemon exec` is not (codex-cli 0.173.0).
    has_arg --no-daemon || cmd=("${cmd[0]}" --no-daemon "${cmd[@]:1}")
    ;;
  opencode)
    has_arg --standalone || extra+=(--standalone)
    ;;
esac

# --- delegate() server --------------------------------------------------------
# Only a deity with the delegate capability gets it: Zeus and the executives,
# which only claude, opencode and hermes may host. A specialist never does: in
# Grok a connected MCP server adds tools past the allowlist (#92 g1, g2).

bridge_path="$(command -v "$BRIDGE" 2>/dev/null || true)"
bridge_cmd="${bridge_path:-$BRIDGE}"
wired=0
notes=()

# mcp_env -> the server's environment as a JSON object: the caller's identity
# and the Herdr Core scope, set here and never left to inheritance (Codex
# strips HC_* from MCP servers, #102 k3). Never HC_TERMINAL_ID: the harness
# passes its own terminal, and this script's would make the launch shell the
# parent of every deity.
mcp_env() {
  jq -cn --arg caller "$slug" --arg harness "$harness" \
    --arg session "${HC_SESSION:-}" --arg socket "${HC_SOCKET:-}" '
    {AGENTHEON_CALLER: $caller, AGENTHEON_HARNESS: $harness}
    + (if $session == "" then {} else {HC_SESSION: $session} end)
    + (if $socket == "" then {} else {HC_SOCKET: $socket} end)'
}

if in_list delegate "${capabilities[@]}"; then
  server_env="$(mcp_env)"
  case "$harness" in
    claude)
      # --strict-mcp-config keeps the user's own MCP servers out, and drops
      # plugin servers too (#102 m1): the server comes in again here, so the
      # tool is mcp__agentheon__delegate. --mcp-config is variadic: a flag
      # must follow its value.
      wired=1
      config="$(jq -cn --arg name "$DELEGATE_SERVER" --arg cmd "$bridge_cmd" \
        --arg root "$ROOT" --argjson env "$server_env" \
        '{mcpServers: {($name): {command: $cmd, args: ["serve", "--root", $root], env: $env}}}')"
      extra+=(--mcp-config "$config" --strict-mcp-config)
      ;;
    opencode)
      # OpenCode 2.4.1 reads OPENCODE_CONFIG_CONTENT as one more config
      # document, after OPENCODE_CONFIG_DIR (`opencode debug config`).
      wired=1
      config="$(jq -cn --arg name "$DELEGATE_SERVER" --arg cmd "$bridge_cmd" \
        --arg root "$ROOT" --argjson env "$server_env" \
        '{mcp: {servers: {($name): {type: "local", command: [$cmd, "serve", "--root", $root], environment: $env}}}}')"
      add_env "OPENCODE_CONFIG_CONTENT=${config}"
      notes+=("gap: OpenCode permissions match an MCP tool as <server>_<tool>, and the ${slug} persona denies every action it does not allow, with no rule for ${DELEGATE_SERVER}_delegate: the server starts, but delegate() stays denied until the persona allows it (#95, #96)")
      ;;
    hermes)
      notes+=("gap: Hermes takes MCP servers from a profile's config only (hermes mcp add), never per launch: ${slug} delegates through its Hermes toolsets, not through delegate() (#98)")
      ;;
    *)
      notes+=("gap: ${harness} gets no delegate() server from the launcher")
      ;;
  esac
fi

# The harness program, by absolute path, so the check below and the launch
# see the same one: Herdr terminals start from the login environment.
prog="${cmd[0]}"
prog_path="$(command -v "$prog" 2>/dev/null || true)"
[[ -n "$prog_path" ]] && cmd[0]="$prog_path"

program=("${cmd[@]}" "${extra[@]}")
argv=()
[[ ${#env_pairs[@]} -gt 0 ]] && argv=(env "${env_pairs[@]}")
argv+=("${program[@]}")

# --- folder: --dir for up, the worktree for task ----------------------------------

wt_action="" wt_cmd=() main_checkout="" top=""
if [[ "$action" == task ]]; then
  command -v git >/dev/null 2>&1 || die "git is required for task"
  git check-ref-format --branch "$branch" >/dev/null 2>&1 || die "invalid branch name: ${branch}"
  repo="${repo:-$PWD}"
  top="$(git -C "$repo" rev-parse --show-toplevel 2>/dev/null)" \
    || die "not a git work tree: ${repo} (task makes a worktree of the repository there; see --repo)"
  common="$(git -C "$top" rev-parse --path-format=absolute --git-common-dir)"
  main_checkout="$top"
  [[ "$(basename "$common")" == .git ]] && main_checkout="$(dirname "$common")"

  existing="$(git -C "$top" worktree list --porcelain \
    | awk -v ref="refs/heads/${branch}" '/^worktree / { p = substr($0, 10) } $0 == "branch " ref { print p; exit }')"
  if [[ -n "$existing" ]]; then
    [[ -z "$wt_path" || "$wt_path" == "$existing" ]] \
      || die "${branch} is already checked out at ${existing}, not at ${wt_path}"
    [[ "$base_set" -eq 0 ]] || warn "--base ignored: ${branch} already has a worktree"
    wt_path="$existing"
    wt_action="reuse"
  else
    wt_path="${wt_path:-$(dirname "$main_checkout")/$(basename "$main_checkout").${branch//\//-}}"
    [[ "$wt_path" == /* ]] || wt_path="${PWD}/${wt_path}"
    [[ ! -e "$wt_path" ]] || die "${wt_path} already exists and is not a worktree of ${branch}: pick another --path"
    remotes="$(git -C "$top" for-each-ref --format='%(refname:strip=3)' refs/remotes | grep -Fxc -- "$branch" || true)"
    if git -C "$top" show-ref --verify --quiet "refs/heads/${branch}" || [[ "$remotes" -eq 1 ]]; then
      # An existing branch, local or on exactly one remote (git tracks it).
      [[ "$base_set" -eq 0 ]] || warn "--base ignored: ${branch} already exists"
      wt_cmd=(git -C "$top" worktree add "$wt_path" "$branch")
    else
      git -C "$top" rev-parse --verify --quiet "${base}^{commit}" >/dev/null \
        || die "unknown --base: ${base}"
      wt_cmd=(git -C "$top" worktree add -b "$branch" "$wt_path" "$base")
    fi
    wt_action="create"
  fi
  folder="$wt_path"
  space="${space:-$branch}"
else
  folder="${folder:-$PWD}"
  [[ -d "$folder" ]] || die "no such folder: ${folder}"
  folder="$(cd "$folder" && pwd)"
  space="${space:-$DEFAULT_SPACE}"
fi
tab="${slug}-${harness}"

# --- Herdr: what the window shows -------------------------------------------------
# `herdr-app ls` talks to the running window and never opens one (herdr-app
# --skill); a bare `herdr-app` would.

layout="" window_error="" space_id="" tab_id="" tab_terminal=""
if ! command -v herdr-app >/dev/null 2>&1; then
  window_error="herdr-app is not on PATH: install the Herdr App (https://herdr.dev)"
elif ! layout="$(herdr-app ls 2>&1)" || ! jq -e '.spaces' >/dev/null 2>&1 <<<"$layout"; then
  window_error="no Herdr App window (${layout//$'\n'/ }): open Herdr yourself, then retry; this script never opens it"
  layout=""
fi
if [[ -n "$layout" ]]; then
  space_id="$(jq -r --arg n "$space" '[.spaces[] | select(.name == $n)][0].id // empty' <<<"$layout")"
  if [[ -n "$space_id" ]]; then
    tab_id="$(jq -r --arg s "$space_id" --arg n "$tab" \
      '[.spaces[] | select(.id == $s) | .tabs[] | select(.name == $n)][0].id // empty' <<<"$layout")"
    tab_terminal="$(jq -r --arg s "$space_id" --arg t "$tab_id" \
      '[.spaces[] | select(.id == $s) | .tabs[] | select(.id == $t) | .terminals[].terminal][0] // empty' <<<"$layout")"
  fi
fi

argv_json="$(json_array "${argv[@]}")"
if [[ -n "$space_id" ]]; then
  herdr_command="tab.new"
  payload="$(jq -cn --arg space "$space_id" --arg name "$tab" --arg folder "$folder" \
    --argjson argv "$argv_json" --argjson focus "$focus" --arg task "$message" '
    {space: $space, name: $name, folder: $folder, argv: $argv, focus: $focus}
    + (if $task == "" then {} else {task: $task} end)')"
else
  herdr_command="space.new"
  payload="$(jq -cn --arg name "$space" --arg tab "$tab" --arg folder "$folder" \
    --argjson argv "$argv_json" --argjson focus "$focus" --arg task "$message" '
    {name: $name, folder: $folder, tab: $tab, argv: $argv, focus: $focus}
    + (if $task == "" then {} else {task: $task} end)')"
fi

# --- run-time checks ---------------------------------------------------------------

problems=()
[[ -z "$window_error" ]] || problems+=("$window_error")
[[ -n "$prog_path" ]] \
  || problems+=("the ${harness} CLI (${prog}) is not on PATH: install it, or pick another --harness")

# codex_trusted PATH... -> success if ~/.codex/config.toml trusts one of PATHs.
# Reads only the [projects."<path>"] tables: the file can hold MCP secrets.
codex_trusted() {
  local config="${CODEX_HOME:-${HOME}/.codex}/config.toml"
  [[ -f "$config" ]] || return 1
  awk '
    FNR == NR { if ($0 != "") want["[projects.\"" $0 "\"]"] = 1; next }
    /^[ \t]*\[/ { line = $0; sub(/[ \t]+$/, "", line); inside = (line in want); next }
    inside && /^[ \t]*trust_level[ \t]*=[ \t]*"trusted"/ { found = 1; exit }
    END { exit !found }' <(printf '%s\n' "$@") "$config"
}

if [[ "$harness" == codex ]]; then
  # Codex applies the trust of a folder in a git project to the repository
  # root, the main checkout of a worktree (#92 x1).
  trust_paths=("$folder")
  if [[ -z "$top" ]] && git -C "$folder" rev-parse --show-toplevel >/dev/null 2>&1; then
    top="$(git -C "$folder" rev-parse --show-toplevel)"
    common="$(git -C "$top" rev-parse --path-format=absolute --git-common-dir)"
    main_checkout="$top"
    [[ "$(basename "$common")" == .git ]] && main_checkout="$(dirname "$common")"
  fi
  [[ -n "$top" ]] && trust_paths+=("$top" "$main_checkout")
  codex_trusted "${trust_paths[@]}" \
    || problems+=("Codex has not trusted ${main_checkout:-$folder}, so its first launch there stops on a trust dialog: trust it yourself once (run codex there and choose to trust it); this script never trusts a folder for you")
fi

if [[ "$harness" == hermes ]]; then
  hermes_home="${HERMES_HOME:-${HOME}/.hermes}"
  [[ -f "${hermes_home}/profiles/${slug}/config.yaml" ]] \
    || problems+=("the Hermes profile ${slug} is not installed under ${hermes_home}/profiles: run ./agentheon.sh install")
fi

if [[ "$wired" -eq 1 ]]; then
  [[ -n "$bridge_path" ]] \
    || problems+=("${BRIDGE} is not on PATH, and ${slug} delegates through it: build and install it with make bridge-install (#96)")
  command -v hc >/dev/null 2>&1 \
    || problems+=("hc (Herdr Core) is not on PATH: the bridge starts each deity with it")
  # HC_SOCKET is required, not only HC_SESSION: the socket file shows that the
  # core runs, and the scope check below must never start a stopped core. A
  # Herdr terminal sets both.
  if [[ -z "${HC_SOCKET:-}" ]]; then
    problems+=("no Herdr Core socket: HC_SOCKET is not set, and the launcher checks the bridge's scope with it. Run this from a terminal of the window's core, or export that core's HC_SOCKET")
  elif [[ ! -S "$HC_SOCKET" ]]; then
    # A file test, not an hc call: hc would start a stopped core.
    problems+=("no Herdr Core listens at HC_SOCKET=${HC_SOCKET}: export the HC_SOCKET of the core the window shows")
  fi
fi

# scope_matches -> success if the Herdr Core scope of this shell is the core
# the window shows: it holds every terminal of the window, each labelled
# "<space> / <tab>" as the window places it. Ids alone are not enough: each
# core numbers its own terminals, so two cores share ids such as t2. A Herdr
# terminal can belong to another core than the window's, so this is checked,
# never assumed. hc can wake a stopped core: this runs once the window answered
# and HC_SOCKET is a live socket. Spaces on another machine are left out.
scope_matches() {
  local held
  held="$(hc ls --json 2>/dev/null)" || return 1
  jq -e --argjson held "$held" '
    ([$held.terminals[] | {key: .address, value: .where}] | from_entries) as $where
    | [.spaces[] | select(.machine == null or .machine == "") | .name as $s | .tabs[] | .name as $t
       | .terminals[] | {id: .terminal, label: "\($s) / \($t)"}]
    | all(.[]; .id as $id | ($where | has($id)) and (($where[$id] // .label) == .label))' \
    <<<"$layout" >/dev/null 2>&1
}

# --- dry run -----------------------------------------------------------------------

print_plan() {
  local pair arg
  echo "${INFO} dry run: nothing is created or started"
  printf '%-9s %s\n' "deity" "${slug} (tier ${tier}, model tier ${model_tier}${model:+: ${model}})"
  printf '%-9s %s\n' "harness" "${harness} (${argv_key} in agentheon.toml)"
  if [[ "$action" == task ]]; then
    if [[ "$wt_action" == reuse ]]; then
      printf '%-9s %s\n' "worktree" "reuse ${wt_path}"
    else
      printf '%-9s' "worktree"
      for arg in "${wt_cmd[@]}"; do printf ' %s' "$(shq "$arg")"; done
      echo
    fi
  fi
  printf '%-9s %s\n' "folder" "$folder"
  printf '%-9s %s\n' "space" "${space} (${space_id:-new}), tab ${tab} (${tab_id:-new})"
  echo "env"
  for pair in "${env_pairs[@]}"; do printf '  %s=%s\n' "${pair%%=*}" "$(shq "${pair#*=}")"; done
  echo "argv"
  for arg in "${program[@]}"; do printf '  %s\n' "$(shq "$arg")"; done
  echo "command"
  if [[ -n "$tab_id" ]]; then
    printf '  %s\n' "none: tab ${tab} exists, a live run focuses it"
  else
    printf '  herdr-app do %s %s\n' "$herdr_command" "$(shq "$payload")"
  fi
}

for note in "${notes[@]}"; do printf '%s %s\n' "$INFO" "$note"; done

if [[ "$dry_run" -eq 1 ]]; then
  print_plan
  [[ -z "$layout" || "$wired" -eq 0 ]] \
    || warn "not checked in a dry run: that the Herdr Core scope is the window's (hc can wake a stopped core)"
  for problem in "${problems[@]}"; do warn "a live run would refuse: ${problem}"; done
  exit 0
fi

# --- live run: refuse before any side effect ------------------------------------------

if [[ -n "$layout" && "$wired" -eq 1 && ${#problems[@]} -eq 0 ]] && ! scope_matches; then
  problems+=("the Herdr Core scope of this shell (HC_SESSION=${HC_SESSION:-}, HC_SOCKET=${HC_SOCKET:-}) is not the core the window shows: the bridge would start deities where nobody sees them. Export the HC_SOCKET (or HC_SESSION) of the window's core, then retry")
fi
if [[ ${#problems[@]} -gt 0 ]]; then
  for problem in "${problems[@]}"; do printf '%s %s\n' "$KO" "$problem" >&2; done
  die "refused: nothing was created or started"
fi

if [[ "$harness" == claude ]] && claude plugin list --json 2>/dev/null \
  | jq -e --arg p "$plugin" 'any(.[]; (.id | startswith($p + "@")) and .enabled)' >/dev/null 2>&1; then
  warn "an installed ${plugin} plugin is enabled in Claude Code too; this session loads the checkout's copy with --plugin-dir"
fi

# Attach: a tab that exists already is shown, never started twice.
if [[ -n "$tab_id" ]]; then
  if [[ "$focus" == true ]]; then
    if ! herdr-app 'do' space.select "$(jq -cn --arg id "$space_id" '{id: $id}')" >/dev/null \
      || ! herdr-app 'do' tab.select "$(jq -cn --arg id "$tab_id" '{id: $id}')" >/dev/null; then
      warn "could not show tab ${tab}: select it in the window"
    fi
  fi
  echo "${OK} ${slug} already has tab ${tab} in space ${space}${tab_terminal:+ (terminal ${tab_terminal})}: nothing started"
  exit 0
fi

if [[ "$wt_action" == create ]]; then
  "${wt_cmd[@]}" || die "git worktree add failed: nothing was started"
  echo "${OK} worktree ${wt_path} (${branch})"
fi

if ! result="$(herdr-app 'do' "$herdr_command" "$payload" 2>&1)" \
  || jq -e 'type == "object" and has("error")' >/dev/null 2>&1 <<<"$result"; then
  die "herdr-app do ${herdr_command} failed: ${result}${wt_action:+ (the worktree ${wt_path} stays; run again to retry)}"
fi
terminal="$(jq -r '.terminal // empty' 2>/dev/null <<<"$result" || true)"

echo "${OK} ${slug} started in ${harness}: space ${space}, tab ${tab}${terminal:+, terminal ${terminal}}"
if [[ -n "$terminal" ]]; then
  echo "   hc read ${terminal}     # its screen"
  echo "   hc attach ${terminal}   # take it over (ctrl+\\ detaches)"
fi
