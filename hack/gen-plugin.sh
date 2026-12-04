#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# gen-plugin.sh — generate the canonical Agent Plugin of the pantheon,
# plugins/agentheon/, from agents/*/README.md (ADR-0007, #94). The output is
# committed, because marketplaces install from git; agents/ stays the only
# hand-edited source.
#
#   plugin.json        Agent Plugins 1.0.0 manifest (https://agent-plugins.org).
#   agents/<slug>.md   one Claude Code subagent per deity: the rendered prompt
#                      (SOUL sections, baseline contract, operating guide,
#                      README body), the model of its tier and the tools of its
#                      capabilities through agentheon.toml [harness.claude.*],
#                      handoffs as an Agent(agentheon:<slug>, ...) allowlist
#                      that leaves out a deity pinned to another harness (it
#                      goes through the bridge), and its vendored skills
#                      preloaded.
#   skills/<name>/     every vendored skill (agents/*/skills/<name>/), once.
#   mcp.json           the delegate() bridge as the stdio MCP server `agentheon`
#                      (#96), for Agent Plugins clients (see emit_mcp_config).
#
# Agent Plugins 1.0.0 defines two portable components, skills/ and mcp.json;
# agents/ follows the Claude Code plugin layout, which Claude Code reads with no
# manifest of its own. The per-runtime manifests and persona adapters in the
# same directory (manifest_plugin_paths in hack/lib-frontmatter.sh) belong to
# hack/gen-manifests.sh (#95): this script skips them in --check and keeps them
# on a rewrite.
#
# Fails when two deities vendor different content under one skill name, when a
# SKILL.md `name:` differs from its directory, or when a rendered agent lacks
# the baseline contract verbatim.
#
# Usage:
#   hack/gen-plugin.sh            regenerate plugins/agentheon/
#   hack/gen-plugin.sh --check    fail if plugins/agentheon/ differs from a fresh
#                                 render (a hand edit, a missing or extra file)

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AGENTS_DIR="${ROOT}/agents"
TEAM_DIR="${ROOT}/team"
# shellcheck source=hack/lib-frontmatter.sh
. "${ROOT}/hack/lib-frontmatter.sh"

export LC_ALL=C

PLUGIN_NAME="agentheon"
PLUGIN_DIR="${ROOT}/plugins/${PLUGIN_NAME}"
PLUGIN_REL="plugins/${PLUGIN_NAME}"
PLUGIN_SCHEMA="https://agent-plugins.org/schemas/1.0.0/plugin.schema.json"
REPO_URL="https://github.com/nlamirault/agentheon"
# The harness whose native names the agent files use.
HARNESS="claude"
# MCP server of the delegate() bridge (#96, ADR-0007) and its cross-harness tool.
# A deity with the delegate capability lists mcp__<server>__delegate.
DELEGATE_SERVER="$(delegate_server)"
DELEGATE_TOOL="$(mcp_tool "$HARNESS" delegate)"
# The bridge binary on PATH (`make bridge-install`) and the MCP configuration
# schema of the same Agent Plugins version as plugin.json.
DELEGATE_COMMAND="agentheon-bridge"
MCP_SCHEMA="${PLUGIN_SCHEMA%/plugin.schema.json}/mcp.schema.json"
# Where the operating guide points for the shared team files: the plugin ships
# none, so it names the repository's team/ directory.
SHARED_CONTEXT="\`team/\` of the [Agentheon repository](${REPO_URL}/tree/main/team)"

MODE="write"
case "${1:-}" in
  "")      ;;
  --check) MODE="check" ;;
  -h | --help) sed -n '7,39p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *)       echo "🔴 unknown argument: $1 (try --help)"; exit 1 ;;
esac

[[ -f "$(agentheon_toml)" ]] || { echo "🔴 $(agentheon_toml) not found"; exit 1; }

errors=0
err() { echo "🔴 $1" >&2; errors=$((errors + 1)); }

# --- roster ---------------------------------------------------------------

declare -A NAME DOMAIN TAGLINE HANDOFFS FILE
declare -a SLUGS=()
shopt -s nullglob
for file in "${AGENTS_DIR}"/*/README.md; do
  n="$(fm_scalar "$file" name)"; [[ -z "$n" ]] && continue
  s="$(printf '%s' "$n" | tr '[:upper:]' '[:lower:]')"
  SLUGS+=("$s"); FILE[$s]="$file"; NAME[$s]="$n"
  DOMAIN[$s]="$(fm_scalar "$file" domain)"; TAGLINE[$s]="$(fm_scalar "$file" tagline)"
  HANDOFFS[$s]="$(fm_list "$file" handoffs | paste -sd' ' -)"
done
[[ ${#SLUGS[@]} -gt 0 ]] || { echo "🔴 no agents under ${AGENTS_DIR}"; exit 1; }

CONTRACT="$(baseline_contract)"
[[ -n "$CONTRACT" ]] || { echo "🔴 no baseline contract in ${TEAM_DIR}/baseline-contract.md"; exit 1; }

# --- helpers --------------------------------------------------------------

# closure SLUG -> every deity reachable from SLUG through handoffs, transitively,
# without SLUG itself, one per line, sorted.
closure() {
  local start="$1" s h
  local -A seen=()
  local -a queue=("$start") next=()
  while [[ ${#queue[@]} -gt 0 ]]; do
    s="${queue[0]}"; queue=("${queue[@]:1}")
    read -ra next <<< "${HANDOFFS[$s]:-}"
    for h in "${next[@]}"; do
      [[ -n "${seen[$h]:-}" || "$h" == "$start" ]] && continue
      seen[$h]=1; queue+=("$h")
    done
  done
  if [[ ${#seen[@]} -gt 0 ]]; then printf '%s\n' "${!seen[@]}" | sort; fi
  return 0
}

# delegation_targets SLUG -> the deities SLUG may spawn natively, sorted. Claude
# enforces the Agent(...) allowlist on the main thread only, and that list binds
# every nested level (ADR-0007, #92 c1, c7), so Zeus names every deity
# reachable through handoffs; any other deity names its direct handoffs.
delegation_targets() {
  local slug="$1"
  local -a direct=()
  if [[ "$(fm_scalar "${FILE[$slug]}" tier)" == orchestrator ]]; then
    closure "$slug"
  else
    read -ra direct <<< "${HANDOFFS[$slug]:-}"
    if [[ ${#direct[@]} -gt 0 ]]; then printf '%s\n' "${direct[@]}" | sort; fi
  fi
  return 0
}

# agent_tools SLUG -> sets TOOLS to the comma-joined `tools:` of a deity: the
# native tools of each of its capabilities through [harness.claude.capabilities],
# in the canonical capability order. A delegate tool carries the allowlist,
# never bare (#92 c10), and delegate adds the bridge's cross-harness tool. A
# deity pinned to another harness is left out of the allowlist: it is reached
# through the bridge only, never as a native subagent (ADR-0007, amendment of
# 2026-12-04). When every target is pinned elsewhere, the delegate tool is left
# out and the bridge's tool stays. Sets a global instead of printing so err()
# counts in this shell.
TOOLS=""
agent_tools() {
  local slug="$1" file="${FILE[$1]}" cap t list target
  local -A have=() seen=()
  local -a found=() targets=()
  while IFS= read -r cap; do [[ -n "$cap" ]] && have[$cap]=1; done < <(fm_list "$file" capabilities)
  while IFS= read -r cap; do
    [[ -n "${have[$cap]:-}" ]] || continue
    while IFS= read -r t; do
      [[ -z "$t" ]] && continue
      if [[ "$cap" == delegate ]]; then
        mapfile -t targets < <(delegation_targets "$slug")
        if [[ ${#targets[@]} -eq 0 ]]; then
          err "${slug}: capability 'delegate' but no handoffs — refusing to render a bare ${t} (ADR-0007)"
          continue
        fi
        list=""
        for target in "${targets[@]}"; do
          [[ -n "${FILE[$target]:-}" ]] && pinned_elsewhere "${FILE[$target]}" "$HARNESS" && continue
          list+="${list:+, }${PLUGIN_NAME}:${target}"
        done
        [[ -n "$list" ]] || continue
        t="${t}(${list})"
      fi
      [[ -n "${seen[$t]:-}" ]] && continue
      seen[$t]=1; found+=("$t")
    done < <(harness_tools "$HARNESS" "$cap")
    if [[ "$cap" == delegate && -z "${seen[$DELEGATE_TOOL]:-}" ]]; then
      seen[$DELEGATE_TOOL]=1; found+=("$DELEGATE_TOOL")
    fi
  done < <(toml_values "" capabilities)
  TOOLS=""
  for t in "${found[@]}"; do TOOLS+="${TOOLS:+, }${t}"; done
}

# render_agent SLUG -> the agents/<slug>.md file of a deity on stdout.
render_agent() {
  local slug="$1" file="${FILE[$1]}" mtier model sk
  local -a skills=()
  mtier="$(fm_scalar "$file" model)"
  model="$(harness_model "$HARNESS" "$mtier")"
  [[ -n "$model" ]] || err "${slug}: no model for tier '${mtier}' in agentheon.toml [harness.${HARNESS}.models]"
  agent_tools "$slug"
  while IFS= read -r sk; do
    [[ -z "$sk" ]] && continue
    if [[ -f "${AGENTS_DIR}/${slug}/skills/${sk}/SKILL.md" ]]; then
      skills+=("${PLUGIN_NAME}:${sk}")
    else
      echo "🟠 ${slug}: skill '${sk}' is not vendored — not preloaded" >&2
    fi
  done < <(fm_list "$file" skills)

  echo "---"
  echo "# Generated by hack/gen-plugin.sh from agents/${slug}/README.md; do not edit."
  echo "# Run \`make plugin\` to regenerate."
  echo "name: ${slug}"
  echo "description: $(json_str "${DOMAIN[$slug]} — ${TAGLINE[$slug]}")"
  echo "model: ${model}"
  echo "tools: ${TOOLS}"
  if [[ ${#skills[@]} -gt 0 ]]; then
    echo "skills:"
    printf '  - %s\n' "${skills[@]}"
  fi
  echo "---"
  echo
  agent_prompt "$file" "$SHARED_CONTEXT" "$CONTRACT" "$HARNESS"
}

# render_manifest -> plugin.json. Agent Plugins 1.0.0 keeps the manifest closed:
# only $schema, name, version, description, author, homepage, repository,
# license, keywords and extensions. No version: release-please versions the
# repository, and a version here would drift on every release.
render_manifest() {
  cat <<JSON
{
  "\$schema": $(json_str "$PLUGIN_SCHEMA"),
  "name": $(json_str "$PLUGIN_NAME"),
  "description": $(json_str "The Agentheon pantheon: Greek-deity software-engineering agents. Zeus routes, executives own a domain, specialists do the work through quality gates. Generated from agents/ by hack/gen-plugin.sh."),
  "author": {
    "name": "Nicolas Lamirault"
  },
  "homepage": $(json_str "$REPO_URL"),
  "repository": $(json_str "$REPO_URL"),
  "license": "Apache-2.0",
  "keywords": ["agents", "subagents", "skills", "orchestration", "pantheon"]
}
JSON
}

# emit_mcp_config DIR -> DIR/mcp.json, the MCP configuration of the plugin
# (Agent Plugins 1.0.0, section 7.2): the delegate() bridge (#96) as the stdio
# server $DELEGATE_SERVER. Its $schema carries the version of plugin.json, as
# the spec requires. The command is the installed binary (`make
# bridge-install`). No --root: an installed plugin is a copy of this directory
# with no checkout above it, and a client expands only ${PLUGIN_ROOT} and
# ${PLUGIN_DATA}, so the bridge reads AGENTHEON_ROOT (and AGENTHEON_WORKDIR,
# the caller and the Herdr scope) from its environment. Claude Code reads
# .mcp.json, not this file: it gets the server from the launcher (#97).
emit_mcp_config() {
  cat > "$1/mcp.json" <<JSON
{
  "\$schema": $(json_str "$MCP_SCHEMA"),
  "mcpServers": {
    $(json_str "$DELEGATE_SERVER"): {
      "type": "stdio",
      "command": $(json_str "$DELEGATE_COMMAND"),
      "args": ["serve"]
    }
  }
}
JSON
}

# index_skills -> SKILL_MANIFEST[agents/<slug>/skills/<name>], one line per
# file: exec bit, sha256, path; and SKILL_IGNORED[...], the files git ignores
# there. Files come from git in a work tree (tracked plus untracked, never
# ignored), so a local .DS_Store never reaches the plugin and a local render
# matches CI; outside git, from find. One listing and one hashing pass for the
# whole tree, never a process per file.
declare -A SKILL_MANIFEST=() SKILL_IGNORED=()
index_skills() {
  local p rel dir x line
  local -a files=() ignored=() kept=()
  local -A hash=()
  if git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    mapfile -d '' -t files < <(git -C "$ROOT" ls-files -z --cached --others --exclude-standard -- agents | sort -zu)
    mapfile -d '' -t ignored < <(git -C "$ROOT" ls-files -z --others --ignored --exclude-standard -- agents)
  else
    mapfile -d '' -t files < <(cd "$ROOT" && find agents -type f -print0 | sort -z)
  fi
  for p in "${files[@]}"; do
    [[ "$p" == agents/*/skills/*/* && -f "${ROOT}/${p}" ]] && kept+=("$p")
  done
  [[ ${#kept[@]} -gt 0 ]] || return 0
  while IFS= read -r line; do
    hash[${line#*  }]="${line%% *}"
  done < <(cd "$ROOT" && printf '%s\0' "${kept[@]}" | xargs -0 shasum -a 256)
  for p in "${kept[@]}"; do
    rel="${p#agents/*/skills/*/}"; dir="${p%/"$rel"}"
    x="-"; [[ -x "${ROOT}/${p}" ]] && x="x"
    SKILL_MANIFEST[$dir]+="${x} ${hash[$p]:-?} ${rel}"$'\n'
  done
  for p in "${ignored[@]}"; do
    [[ "$p" == agents/*/skills/*/* ]] || continue
    rel="${p#agents/*/skills/*/}"; dir="${p%/"$rel"}"
    SKILL_IGNORED[$dir]+="${rel}"$'\n'
  done
  return 0
}

# copy_skills DEST -> skills/<name>/ deduplicated from agents/*/skills/<name>/;
# the first deity in slug order supplies the files, modes kept. Sets NSKILLS.
NSKILLS=0
copy_skills() {
  local dest="$1" slug dir rel name fm f
  local -A owner=()
  index_skills
  for slug in "${SLUGS[@]}"; do
    for dir in "${AGENTS_DIR}/${slug}/skills"/*/; do
      dir="${dir%/}"; rel="agents/${slug}/skills/${dir##*/}"; name="${dir##*/}"
      [[ -f "${dir}/SKILL.md" ]] || continue
      if [[ -n "${owner[$name]:-}" ]]; then
        [[ "${SKILL_MANIFEST[$rel]:-}" == "${SKILL_MANIFEST[agents/${owner[$name]}/skills/${name}]:-}" ]] \
          || err "skill '${name}': agents/${owner[$name]}/skills/${name} and ${rel} differ — vendor the same content under one name"
        continue
      fi
      owner[$name]="$slug"
      fm="$(fm_scalar "${dir}/SKILL.md" name)"
      [[ "$fm" == "$name" ]] \
        || err "skill '${name}': ${rel}/SKILL.md has name '${fm}' — Agent Skills requires the directory name"
      mkdir -p "${dest}/skills/${name}"
      cp -Rp "${dir}/." "${dest}/skills/${name}/"
      if [[ -n "${SKILL_IGNORED[$rel]:-}" ]]; then
        while IFS= read -r f; do
          [[ -n "$f" ]] && rm -f "${dest}/skills/${name}/${f}"
        done <<< "${SKILL_IGNORED[$rel]}"
        find "${dest}/skills/${name}" -mindepth 1 -type d -empty -delete
      fi
    done
  done
  NSKILLS="${#owner[@]}"
}

# assert_contract DIR -> every agent file under DIR carries the baseline
# contract verbatim.
assert_contract() {
  local f
  for f in "$1"/agents/*.md; do
    [[ "$(<"$f")" == *"$CONTRACT"* ]] || err "${f#"$1"/}: baseline contract missing or altered"
  done
}

# --- render ---------------------------------------------------------------

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
rendered="${tmp}/${PLUGIN_NAME}"
mkdir -p "${rendered}/agents" "${rendered}/skills"

render_manifest > "${rendered}/plugin.json"
emit_mcp_config "$rendered"
# One background job per deity: the persona helpers fork a lot, and the agents
# do not depend on each other. Each job reports its error count in a file.
declare -A JOBS=()
for slug in "${SLUGS[@]}"; do
  (
    render_agent "$slug" > "${rendered}/agents/${slug}.md"
    echo "$errors" > "${tmp}/${slug}.errors"
  ) 2> "${tmp}/${slug}.log" &
  JOBS[$slug]=$!
done
copy_skills "$rendered"
for slug in "${SLUGS[@]}"; do
  wait "${JOBS[$slug]}" || err "${slug}: rendering failed"
  cat "${tmp}/${slug}.log" >&2
  errors=$((errors + $(cat "${tmp}/${slug}.errors" 2>/dev/null || echo 0)))
done
assert_contract "$rendered"

if [[ $errors -gt 0 ]]; then
  echo "🔴 ${errors} error(s) — ${PLUGIN_REL} not written" >&2
  exit 1
fi

# --- check or write -------------------------------------------------------

# exec_bits DIR -> the files under DIR with the owner exec bit, sorted.
exec_bits() { (cd "$1" && find . -type f -perm -u+x | sort); }

# git_ignored PATH -> success if git would commit nothing under PATH (a file or
# a dir that git ignores, such as a Finder .DS_Store or a linter cache). CI never
# sees such a path, so the drift check skips it.
git_ignored() {
  git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1 || return 1
  [[ -z "$(git -C "$ROOT" ls-files --cached --others --exclude-standard -- "$1" 2>/dev/null)" ]]
}

# The per-runtime manifests and persona adapters under plugins/<plugin>/ belong
# to hack/gen-manifests.sh, which checks them itself: skip them here.
declare -A MANIFEST_OWNED=()
while IFS= read -r p; do MANIFEST_OWNED[$p]=1; done < <(manifest_plugin_paths)

# manifest_owned PATH -> success if PATH (relative to the plugin, "./" allowed)
# is, or lies under, a path hack/gen-manifests.sh owns.
manifest_owned() { local p="${1#./}"; [[ -n "${MANIFEST_OWNED[${p%%/*}]:-}" ]]; }

if [[ "$MODE" == check ]]; then
  [[ -d "$PLUGIN_DIR" ]] || { echo "🔴 ${PLUGIN_REL} missing — run: make plugin"; exit 1; }
  : > "${tmp}/drift.diff"
  while IFS= read -r line; do
    if [[ "$line" == "Only in ${PLUGIN_DIR}"* ]]; then
      where="${line#Only in }"
      [[ "${where%%: *}" == "$PLUGIN_DIR" ]] && manifest_owned "${where#*: }" && continue
      git_ignored "${where%%: *}/${where#*: }" && continue
    fi
    printf '%s\n' "$line" >> "${tmp}/drift.diff"
  done < <(diff -r "$rendered" "$PLUGIN_DIR" 2>&1 || true)
  committed_exec="$(exec_bits "$PLUGIN_DIR" | while IFS= read -r f; do manifest_owned "$f" || git_ignored "${PLUGIN_DIR}/${f#./}" || echo "$f"; done)"
  [[ "$(exec_bits "$rendered")" == "$committed_exec" ]] || echo "exec bits differ" >> "${tmp}/drift.diff"
  drift=0; [[ -s "${tmp}/drift.diff" ]] && drift=1
  assert_contract "$PLUGIN_DIR"
  if [[ $drift -ne 0 || $errors -gt 0 ]]; then
    sed "s|${tmp}/${PLUGIN_NAME}|<generated>|g; s|${ROOT}/||g" "${tmp}/drift.diff" | head -40
    echo "🔴 ${PLUGIN_REL} is out of sync with agents/ — never edit it by hand; run: make plugin"
    exit 1
  fi
  echo "🟢 ${PLUGIN_REL} in sync (${#SLUGS[@]} agents, ${NSKILLS} skills)"
  exit 0
fi

mkdir -p "$(dirname "$PLUGIN_DIR")"
# Keep what hack/gen-manifests.sh wrote: move it into the new render first.
for p in "${!MANIFEST_OWNED[@]}"; do
  if [[ -e "${PLUGIN_DIR}/${p}" || -L "${PLUGIN_DIR}/${p}" ]]; then mv "${PLUGIN_DIR}/${p}" "${rendered}/${p}"; fi
done
rm -rf "${PLUGIN_DIR:?}"
mv "$rendered" "$PLUGIN_DIR"
echo "🟢 ${PLUGIN_REL}: plugin.json, ${#SLUGS[@]} agents, ${NSKILLS} skills"
