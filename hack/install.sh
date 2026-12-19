#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# install.sh — install the Agentheon agents into a Hermes Agent (>= 1.0.0) host,
# one Hermes agent (profile) per agents/<slug>/, so each one shows up in the
# Agents view of the Desktop app and the Webapp.
#
# For each agent, and safe to run again:
#   0. Skips an agent that exists but was not installed from Agentheon, or was
#      installed for another domain (ADR-0009 changed Zeus' and Athena's): its
#      memories would carry over to the new persona. Export and delete it first.
#   1. `hermes profile create <slug>` when the agent does not exist yet. The new
#      agent gets the current agent's model and provider keys, without bot tokens
#      or allowlists, and shares its logins (Hermes' default for a blank agent).
#   2. `hermes profile install agents/<slug> --force` lays the distribution over
#      it: SOUL.md and distribution.yaml only. Later, `hermes profile update
#      <slug>` refreshes it from this checkout.
#   3. `hermes profile describe <slug> --text ...` sets the role other agents
#      read in the teammate roster.
#   4. Writes the Agents-view presentation (title, description, color) under
#      `ui_meta.hermes-bots` in the agent's profile.yaml, once. After that the
#      Agents view owns it: an edit made there is never overwritten.
#
# The host's multiplexing gateway serves new agents on its own. Each agent's
# canonical "Bot Chat" is created by the Agents view on the first click. Its
# Telegram bot token goes in its own .env, by hand: see
# docs/how-to/set-up-telegram-bots.md.
#
# Exit: 0 when every agent is installed, 1 when one was skipped.
#
# Usage: hack/install.sh [--dry-run] [<slug>...]
#   No slug installs every agent under agents/.
#
# Environment:
#   HERMES_BIN   the hermes command (default: hermes)
#   HERMES_ROOT  the Hermes root home that holds profiles/ (default: ~/.hermes)

MIN_HERMES_VERSION="1.0.0"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AGENTS_DIR="${REPO_ROOT}/agents"
HERMES_BIN="${HERMES_BIN:-hermes}"
HERMES_ROOT="${HERMES_ROOT:-${HOME}/.hermes}"

DRY_RUN=0
SLUGS=()
SKIPPED=()

usage() {
  sed -n '/^# Usage:/,/^#   HERMES_ROOT/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"
}

log() { echo "🔵 $*"; }
ok() { echo "🟢 $*"; }
die() {
  echo "🔴 $*" >&2
  exit 1
}

# run <cmd...> — print the command, and run it unless --dry-run.
run() {
  echo "  + $*"
  if [[ "${DRY_RUN}" -eq 0 ]]; then
    "$@"
  fi
}

# fm <file> <key> — a scalar from the file's YAML frontmatter, unquoted.
fm() {
  awk -v key="$2" '
    NR == 1 && $0 == "---" { f = 1; next }
    f && $0 == "---" { exit }
    f && index($0, key ": ") == 1 {
      v = substr($0, length(key) + 3)
      gsub(/^"|"$/, "", v)
      print v
      exit
    }' "$1"
}

# yaml_quote <text> — the text as a double-quoted YAML scalar.
yaml_quote() {
  local s="${1//\\/\\\\}"
  printf '"%s"' "${s//\"/\\\"}"
}

# version_ge <a> <b> — true when version a >= version b.
version_ge() {
  [[ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -n 1)" == "$2" ]]
}

check_hermes() {
  command -v "${HERMES_BIN}" >/dev/null 2>&1 || die "${HERMES_BIN} not found. Install Hermes Agent ${MIN_HERMES_VERSION} or later."
  local version
  version="$("${HERMES_BIN}" --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1 || true)"
  [[ -n "${version}" ]] || die "Cannot read the version of ${HERMES_BIN}."
  version_ge "${version}" "${MIN_HERMES_VERSION}" || die "Hermes Agent ${version} is too old: Agentheon needs ${MIN_HERMES_VERSION} or later."
  ok "Hermes Agent ${version}"
}

# write_roster_meta <slug> <title> <description> <color>
write_roster_meta() {
  local slug="$1" title="$2" description="$3" color="$4"
  local meta="${HERMES_ROOT}/profiles/${slug}/profile.yaml"

  if [[ -f "${meta}" ]] && grep -q '^ui_meta:' "${meta}"; then
    log "${slug}: Agents view metadata already set, kept as is"
    return
  fi

  local block
  block="$(printf 'ui_meta:\n  hermes-bots:\n    title: %s\n    description: %s\n    color: %s\n' \
    "$(yaml_quote "${title}")" "$(yaml_quote "${description}")" "$(yaml_quote "${color}")")"

  echo "  + append to ${meta}:"
  while IFS= read -r line; do
    echo "      ${line}"
  done <<<"${block}"
  if [[ "${DRY_RUN}" -eq 0 ]]; then
    # Start on a new line when the file does not end with one.
    if [[ -s "${meta}" && -n "$(tail -c 1 "${meta}")" ]]; then
      echo >>"${meta}"
    fi
    echo "${block}" >>"${meta}"
  fi
}

# profile_exists <profile_dir> — a live Hermes agent lives there. A directory
# without any of these files is an empty shell that `hermes profile create`
# replaces.
profile_exists() {
  local f
  for f in config.yaml .env SOUL.md profile.yaml auth.json state.db; do
    [[ -e "$1/${f}" ]] && return 0
  done
  return 1
}

# installed_domain <distribution.yaml> — the domain an installed agent was
# installed for: the description up to " — ".
installed_domain() {
  local description
  description="$(awk -F': ' '$1 == "description" { sub(/^[^:]*: /, ""); gsub(/^"|"$/, ""); print; exit }' "$1")"
  echo "${description%% — *}"
}

# skip_profile <slug> <reason...> — leave an existing agent alone, and say how
# to start it clean.
skip_profile() {
  local slug="$1"
  shift
  echo "🟠 ${slug}: $*"
  echo "   Installing over it would keep its memories and sessions under the new persona,"
  echo "   so it is skipped. Back it up and delete it, then run the installer again:"
  echo "   hermes profile export ${slug} && hermes profile delete ${slug}"
  SKIPPED+=("${slug}")
}

# check_existing <slug> <profile_dir> <domain> — 0 when the agent can be
# installed over, 1 when it is skipped.
check_existing() {
  local slug="$1" profile_dir="$2" domain="$3"
  if [[ ! -f "${profile_dir}/distribution.yaml" ]]; then
    # An earlier Agentheon, or a hand-made agent of the same name.
    local leftovers=() found
    if [[ -f "${profile_dir}/cron/jobs.json" ]] && grep -q '"id"' "${profile_dir}/cron/jobs.json"; then
      leftovers+=("cron jobs (cron/jobs.json)")
    fi
    [[ -f "${profile_dir}/mcp.json" ]] && leftovers+=("MCP servers (mcp.json)")
    grep -qE '^(platform_toolsets|toolsets):' "${profile_dir}/config.yaml" 2>/dev/null &&
      leftovers+=("toolset limits (config.yaml)")
    skip_profile "${slug}" "this agent was not installed from Agentheon."
    if [[ ${#leftovers[@]} -gt 0 ]]; then
      printf -v found '%s, ' "${leftovers[@]}"
      echo "   Found: ${found%, }."
    fi
    return 1
  fi
  local installed
  installed="$(installed_domain "${profile_dir}/distribution.yaml")"
  if [[ "${installed}" != "${domain}" ]]; then
    skip_profile "${slug}" "this agent was installed for another domain (${installed}, now ${domain})."
    return 1
  fi
  return 0
}

install_agent() {
  local slug="$1"
  local dir="${AGENTS_DIR}/${slug}"
  [[ -f "${dir}/distribution.yaml" ]] || die "agents/${slug}: no distribution.yaml"

  local name domain tagline color
  name="$(fm "${dir}/README.md" name)"
  domain="$(fm "${dir}/README.md" domain)"
  tagline="$(fm "${dir}/README.md" tagline)"
  color="$(fm "${dir}/README.md" color)"
  [[ -n "${name}" && -n "${domain}" && -n "${tagline}" && -n "${color}" ]] ||
    die "agents/${slug}/README.md: name, domain, tagline and color are required"

  log "${name} (${slug})"
  local profile_dir="${HERMES_ROOT}/profiles/${slug}"
  if profile_exists "${profile_dir}"; then
    check_existing "${slug}" "${profile_dir}" "${domain}" || return 0
    log "${slug}: agent exists, keeping its model, keys and memories"
  else
    run "${HERMES_BIN}" profile create "${slug}"
  fi
  run "${HERMES_BIN}" profile install "${dir}" --name "${slug}" --force --yes
  run "${HERMES_BIN}" profile describe "${slug}" --text "${domain} — ${tagline}"
  write_roster_meta "${slug}" "${name}" "${tagline}" "${color}"
}

main() {
  while [[ $# -gt 0 ]]; do
    case "$1" in
    --dry-run) DRY_RUN=1 ;;
    -h | --help)
      usage
      exit 0
      ;;
    -*) die "unknown option: $1" ;;
    *) SLUGS+=("$1") ;;
    esac
    shift
  done

  if [[ ${#SLUGS[@]} -eq 0 ]]; then
    local dir
    for dir in "${AGENTS_DIR}"/*/; do
      SLUGS+=("$(basename "${dir}")")
    done
  fi

  if [[ "${DRY_RUN}" -eq 1 ]]; then
    log "Dry run: nothing is changed"
  else
    check_hermes
  fi

  local slug
  for slug in "${SLUGS[@]}"; do
    install_agent "${slug}"
  done

  local done_slugs=() skipped
  for slug in "${SLUGS[@]}"; do
    [[ " ${SKIPPED[*]-} " == *" ${slug} "* ]] || done_slugs+=("${slug}")
  done

  if [[ "${DRY_RUN}" -eq 1 ]]; then
    ok "Dry run done: ${done_slugs[*]-}"
  else
    ok "Installed: ${done_slugs[*]-}"
    log "Open the Agents view in the Desktop app or the Webapp: each agent is listed with its title and color."
  fi
  if [[ ${#SKIPPED[@]} -gt 0 ]]; then
    printf -v skipped '%s ' "${SKIPPED[@]}"
    die "Skipped: ${skipped% }. See docs/how-to/install-the-pantheon.md."
  fi
}

main "$@"
