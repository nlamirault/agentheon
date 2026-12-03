#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# validate-agents.sh — lint every agent profile (agents/*/README.md) against the
# frontmatter schema so 21+ profiles never drift. Fails on any error; skills that
# are vendored at install time only warn.
#
# Checks:
#   - agentheon.toml is well formed: a known default harness and a plugin
#     name; per harness, eligible deity tiers, a launch command, a task with
#     {task} and a persona with {slug} when set, models only for known model
#     tiers, and a native mapping for every capability; Zeus and the executives
#     only on claude, opencode or hermes (ADR-0007)
#   - required scalar fields present
#   - model         a model tier from agentheon.toml (deep | standard | fast)
#   - capabilities  non-empty list of capabilities from agentheon.toml, no
#                   duplicates; orchestrator and executive: read + delegate only
#                   (ADR-0001, ADR-0004); the old `tools`/`toolsets` are rejected
#   - harness       optional; a harness id from agentheon.toml that may host the
#                   deity's tier, with a model for its tier and native tools for
#                   each of its capabilities (ADR-0007). Unset resolves to the
#                   caller's harness at run time, so it is not checked here.
#   - reasoning  in {high, medium, low}
#   - order      unique positive integer
#   - color      #rrggbb hex
#   - tier       in {orchestrator, executive, specialist} (optional; default specialist)
#   - name slug matches its directory
#   - name and each alias unique across all agents
#   - handoffs reference an existing agent, never self
#   - every non-Zeus agent is reachable (listed in some agent's handoffs)
#
# Exit: 0 all good, 1 one or more errors.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AGENTS_DIR="${ROOT}/agents"

# shellcheck source=hack/lib-frontmatter.sh
. "${ROOT}/hack/lib-frontmatter.sh"

REQUIRED=(name title domain emoji color model order reasoning tagline)
errors=0
warnings=0
err()  { echo "🔴 $1"; errors=$((errors + 1)); }
warn() { echo "🟠 $1"; warnings=$((warnings + 1)); }

# in_list WORD ITEM... -> success if WORD is one of the ITEMs.
in_list() { local w="$1" i; shift; for i in "$@"; do [[ "$w" == "$i" ]] && return 0; done; return 1; }

DEITY_TIERS=(orchestrator executive specialist)
# ADR-0007: only these harnesses restrict a deity to read + delegate, so only
# they may host Zeus (orchestrator) and the executives.
RESTRICTED_HOSTS=(claude opencode hermes)
# ADR-0001, ADR-0004: Zeus and the executives delegate and read, nothing else.
RESTRICTED_CAPS=(delegate read)

# --- pass 0: agentheon.toml ----------------------------------------------

TOML="$(agentheon_toml)"
[[ -f "$TOML" ]] || { err "agentheon.toml not found at ${TOML}"; exit 1; }
mapfile -t HARNESSES < <(harness_ids)
mapfile -t MODEL_TIERS < <(toml_values "" model_tiers)
mapfile -t CAPS < <(toml_values "" capabilities)
[[ ${#HARNESSES[@]} -gt 0 ]] || err "agentheon.toml: no [harness.<id>] table"
[[ ${#MODEL_TIERS[@]} -gt 0 ]] || err "agentheon.toml: model_tiers is empty"
[[ ${#CAPS[@]} -gt 0 ]] || err "agentheon.toml: capabilities is empty"
default_harness="$(toml_values "" default_harness)"
in_list "$default_harness" "${HARNESSES[@]}" \
  || err "agentheon.toml: default_harness '${default_harness}' is not a [harness.<id>] table"
[[ -n "$(toml_values "" plugin)" ]] || err "agentheon.toml: plugin (the plugin name, {plugin}) is not set"

for h in "${HARNESSES[@]}"; do
  mapfile -t elig < <(toml_values "harness.${h}" eligible_tiers)
  [[ ${#elig[@]} -gt 0 ]] || err "agentheon.toml: [harness.${h}] has no eligible_tiers"
  for t in "${elig[@]}"; do
    in_list "$t" "${DEITY_TIERS[@]}" \
      || err "agentheon.toml: [harness.${h}] eligible tier '${t}' not in {${DEITY_TIERS[*]}}"
    if [[ "$t" != specialist ]] && ! in_list "$h" "${RESTRICTED_HOSTS[@]}"; then
      err "agentheon.toml: [harness.${h}] cannot host '${t}' — only ${RESTRICTED_HOSTS[*]} restrict a deity to read + delegate (ADR-0007)"
    fi
  done
  [[ -n "$(toml_values "harness.${h}" launch)" ]] || err "agentheon.toml: [harness.${h}] has no launch command"
  # A task is free text: it must follow "--" or be bound to its option
  # ("--opt={task}"), so that a task starting with "-" is never read as a flag.
  mapfile -t task < <(toml_values "harness.${h}" task)
  if [[ ${#task[@]} -gt 0 ]]; then
    task_ok=0 task_n=0
    for i in "${!task[@]}"; do
      [[ "${task[$i]}" == *"{task}"* ]] || continue
      task_n=$((task_n + 1))
      if [[ "${task[$i]}" == "{task}" && $i -gt 0 && "${task[$((i - 1))]}" == "--" ]]; then
        task_ok=1
      elif [[ "${task[$i]}" =~ ^--[A-Za-z0-9-]+=\{task\}$ ]]; then
        task_ok=1
      fi
    done
    [[ $task_n -eq 1 ]] || task_ok=0
    [[ $task_ok -eq 1 ]] \
      || err "agentheon.toml: [harness.${h}] task must hold {task} once, after \"--\" or as \"--<option>={task}\""
  fi
  persona="$(toml_values "harness.${h}" persona)"
  [[ -z "$persona" || "$persona" == *"{slug}"* ]] || err "agentheon.toml: [harness.${h}] persona has no {slug} placeholder"
  while read -r t; do
    [[ -z "$t" ]] && continue
    in_list "$t" "${MODEL_TIERS[@]}" \
      || err "agentheon.toml: [harness.${h}.models] '${t}' is not a model tier {${MODEL_TIERS[*]}}"
  done < <(toml_keys "harness.${h}.models")
  mapfile -t mapped < <(toml_keys "harness.${h}.capabilities")
  for c in "${CAPS[@]}"; do
    in_list "$c" "${mapped[@]}" \
      || err "agentheon.toml: [harness.${h}.capabilities] does not map '${c}' (use [] when the harness has no native tool)"
  done
  for c in "${mapped[@]}"; do
    in_list "$c" "${CAPS[@]}" \
      || err "agentheon.toml: [harness.${h}.capabilities] '${c}' is not a capability {${CAPS[*]}}"
  done
done
# The Hermes adapter needs a toolset template for every deity tier.
mapfile -t hermes_tiers < <(toml_keys harness.hermes.toolsets)
for t in "${DEITY_TIERS[@]}"; do
  in_list "$t" "${hermes_tiers[@]}" || err "agentheon.toml: [harness.hermes.toolsets] has no '${t}' entry"
done

declare -A SLUGS ORDERS ALIAS_OWNER
declare -a ALL_SLUGS
declare -A HANDOFF_TARGETS

shopt -s nullglob
files=("${AGENTS_DIR}"/*/README.md)
[[ ${#files[@]} -eq 0 ]] && { err "no agents found under ${AGENTS_DIR}"; exit 1; }

# --- pass 1: per-agent field validation -----------------------------------

for file in "${files[@]}"; do
  dir="$(basename "$(dirname "$file")")"
  name="$(fm_scalar "$file" name)"
  rel="agents/${dir}/README.md"

  for key in "${REQUIRED[@]}"; do
    [[ -z "$(fm_scalar "$file" "$key")" ]] && err "${rel}: missing required field '${key}'"
  done
  [[ -z "$name" ]] && continue
  slug="$(echo "$name" | tr '[:upper:]' '[:lower:]')"

  [[ "$slug" == "$dir" ]] || err "${rel}: name '${name}' (slug '${slug}') does not match directory '${dir}'"
  [[ -n "${SLUGS[$slug]:-}" ]] && err "${rel}: duplicate agent name '${name}'"
  SLUGS[$slug]=1
  ALL_SLUGS+=("$slug")

  model="$(fm_scalar "$file" model)"
  [[ -z "$model" ]] || in_list "$model" "${MODEL_TIERS[@]}" \
    || err "${rel}: model '${model}' not a model tier {${MODEL_TIERS[*]}}"

  reasoning="$(fm_scalar "$file" reasoning)"
  case "$reasoning" in high | medium | low) ;; *) err "${rel}: reasoning '${reasoning}' not in {high, medium, low}" ;; esac

  # tier is optional; absent means specialist. Only orchestrator/executive are
  # declared explicitly. Governs the two-tier routing graph (Zeus → executive →
  # specialist) and how the routing matrix and showcase group agents.
  tier="$(fm_scalar "$file" tier)"
  case "$tier" in "" | orchestrator | executive | specialist) ;; *) err "${rel}: tier '${tier}' not in {orchestrator, executive, specialist}" ;; esac
  tier="${tier:-specialist}"

  # Schema v2 (ADR-0007): abstract capabilities replace Claude tool names
  # (`tools:`) and Hermes toolsets (`toolsets:`); agentheon.toml maps them.
  for old in tools toolsets; do
    fm_has "$file" "$old" && err "${rel}: '${old}:' is replaced by 'capabilities:' (agentheon.toml maps them per harness)"
  done
  mapfile -t caps < <(fm_list "$file" capabilities)
  [[ ${#caps[@]} -gt 0 ]] || err "${rel}: missing required list 'capabilities'"
  declare -A seen_cap=()
  for c in "${caps[@]}"; do
    in_list "$c" "${CAPS[@]}" || { err "${rel}: capability '${c}' not in {${CAPS[*]}}"; continue; }
    [[ -n "${seen_cap[$c]:-}" ]] && err "${rel}: capability '${c}' listed twice"
    seen_cap[$c]=1
    if [[ "$tier" != specialist ]] && ! in_list "$c" "${RESTRICTED_CAPS[@]}"; then
      err "${rel}: tier '${tier}' may only have {${RESTRICTED_CAPS[*]}}, not '${c}' (ADR-0001, ADR-0004)"
    fi
  done
  unset seen_cap

  # harness is optional: unset resolves to the caller's harness at run time
  # (ADR-0007), so only an explicit value is checked here.
  harness="$(fm_scalar "$file" harness)"
  if [[ -n "$harness" ]]; then
    if ! in_list "$harness" "${HARNESSES[@]}"; then
      err "${rel}: harness '${harness}' not in {${HARNESSES[*]}}"
    else
      mapfile -t elig < <(toml_values "harness.${harness}" eligible_tiers)
      in_list "$tier" "${elig[@]}" \
        || err "${rel}: harness '${harness}' cannot host tier '${tier}' — it hosts {${elig[*]}} (ADR-0007)"
      [[ -z "$model" || -n "$(harness_model "$harness" "$model")" ]] \
        || err "${rel}: harness '${harness}' has no model for tier '${model}' in agentheon.toml"
      for c in "${caps[@]}"; do
        in_list "$c" "${CAPS[@]}" || continue
        [[ -n "$(harness_tools "$harness" "$c")" ]] \
          || err "${rel}: harness '${harness}' has no native tool for capability '${c}' in agentheon.toml"
      done
    fi
  fi

  color="$(fm_scalar "$file" color)"
  [[ "$color" =~ ^#[0-9a-fA-F]{6}$ ]] || err "${rel}: color '${color}' is not a #rrggbb hex value"

  # Persona fields are optional, but if present must be well-formed so they
  # translate cleanly into the generated SOUL.md voice (Identity / Style /
  # Avoid) across all agents.
  big_five="$(fm_scalar "$file" big_five)"
  if [[ -n "$big_five" ]]; then
    [[ "$big_five" =~ ^O[0-9]{1,3}\ C[0-9]{1,3}\ E[0-9]{1,3}\ A[0-9]{1,3}\ N[0-9]{1,3}$ ]] \
      || err "${rel}: big_five '${big_five}' must be 'O<n> C<n> E<n> A<n> N<n>' with n in 0–100"
  else
    warn "${rel}: no big_five — persona block will be thinner"
  fi
  archetype="$(fm_scalar "$file" archetype)"
  [[ -z "$archetype" ]] && warn "${rel}: no archetype — persona block will be thinner"
  [[ -n "$archetype" && "$archetype" == *" "* ]] \
    && err "${rel}: archetype '${archetype}' must be dot-joined tokens, no spaces"
  comm_style="$(fm_scalar "$file" comm_style)"
  [[ -n "$comm_style" && "$comm_style" == *" "* ]] \
    && err "${rel}: comm_style '${comm_style}' must be dot-joined tokens, no spaces"

  order="$(fm_scalar "$file" order)"
  if [[ "$order" =~ ^[0-9]+$ ]]; then
    [[ -n "${ORDERS[$order]:-}" ]] && err "${rel}: duplicate order '${order}' (also ${ORDERS[$order]})"
    ORDERS[$order]="$name"
  else
    err "${rel}: order '${order}' is not a positive integer"
  fi

  while read -r a; do
    [[ -z "$a" ]] && continue
    [[ -n "${ALIAS_OWNER[$a]:-}" ]] && err "${rel}: alias '${a}' already used by ${ALIAS_OWNER[$a]}"
    [[ -n "${SLUGS[$a]:-}" && "$a" != "$slug" ]] && err "${rel}: alias '${a}' collides with an agent name"
    ALIAS_OWNER[$a]="$name"
  done < <(fm_list "$file" aliases)

  # Skills are vendored at install time; only warn if a declared skill dir is absent.
  while read -r sk; do
    [[ -z "$sk" ]] && continue
    [[ -d "${AGENTS_DIR}/${dir}/skills/${sk}" ]] || warn "${rel}: skill '${sk}' not vendored on disk (installed later)"
  done < <(fm_list "$file" skills)
done

# --- pass 2: cross-agent handoff graph ------------------------------------

for file in "${files[@]}"; do
  dir="$(basename "$(dirname "$file")")"
  name="$(fm_scalar "$file" name)"
  slug="$(echo "$name" | tr '[:upper:]' '[:lower:]')"
  rel="agents/${dir}/README.md"
  while read -r h; do
    [[ -z "$h" ]] && continue
    [[ "$h" == "$slug" ]] && err "${rel}: agent hands off to itself ('${h}')"
    [[ -n "${SLUGS[$h]:-}" ]] || err "${rel}: handoff '${h}' is not an existing agent"
    HANDOFF_TARGETS[$h]=1
  done < <(fm_list "$file" handoffs)
done

# Every specialist must be reachable — routed to by at least one agent (Zeus).
for slug in "${ALL_SLUGS[@]}"; do
  [[ "$slug" == "zeus" ]] && continue
  [[ -n "${HANDOFF_TARGETS[$slug]:-}" ]] || err "agent '${slug}' is an orphan — no agent hands off to it (add it to Zeus)"
done

echo
if [[ $errors -eq 0 ]]; then
  echo "🟢 ${#ALL_SLUGS[@]} agents valid (${warnings} warning(s))"
  exit 0
fi
echo "🔴 ${errors} error(s), ${warnings} warning(s) across ${#ALL_SLUGS[@]} agents"
exit 1
