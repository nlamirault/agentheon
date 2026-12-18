#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# validate-agents.sh — check every agents/<slug>/ before it reaches a Hermes host:
#   - README.md frontmatter carries what the website and the installer read;
#   - handoffs name agents that exist;
#   - distribution.yaml is named after its directory and requires Hermes >= 1.0.0;
#   - SOUL.md opens with the agent's heading and ends with the shared
#     "Non-Negotiable Boundaries" section, identical in every agent.
#
# Usage: hack/validate-agents.sh
# Exit:  0 when every agent is valid, 1 otherwise.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AGENTS_DIR="${REPO_ROOT}/agents"
CONTRACT_HEADING="## Non-Negotiable Boundaries"
REQUIRED_KEYS=(name title domain emoji color tagline order)

errors=0
err() {
  echo "🔴 $1"
  errors=$((errors + 1))
}

# frontmatter <file> — the lines between the two leading "---".
frontmatter() {
  awk 'NR == 1 && $0 == "---" { f = 1; next } f && $0 == "---" { exit } f' "$1"
}

# scalar <file> <key> — a top-level scalar from the frontmatter, unquoted.
scalar() {
  frontmatter "$1" | awk -v key="$2" 'index($0, key ": ") == 1 {
    v = substr($0, length(key) + 3); gsub(/^"|"$/, "", v); print v; exit }'
}

# list <file> <key> — the items of a top-level frontmatter list.
list() {
  frontmatter "$1" | awk -v key="$2" '
    $0 == key ":" { f = 1; next }
    f && /^  - / { sub(/^  - /, ""); print; next }
    f { exit }'
}

# contract <soul> — the shared boundaries section, from its heading to the end.
contract() {
  awk -v h="${CONTRACT_HEADING}" '$0 == h { f = 1 } f' "$1"
}

reference_slug=""
reference_contract=""

for dir in "${AGENTS_DIR}"/*/; do
  slug="$(basename "${dir}")"
  readme="${dir}README.md"
  soul="${dir}SOUL.md"
  dist="${dir}distribution.yaml"

  [[ "${slug}" =~ ^[a-z][a-z0-9-]*$ ]] || err "${slug}: directory name must be a lowercase slug"

  for f in README.md SOUL.md distribution.yaml avatar.svg; do
    [[ -f "${dir}${f}" ]] || err "${slug}: missing ${f}"
  done

  if [[ -f "${readme}" ]]; then
    for key in "${REQUIRED_KEYS[@]}"; do
      [[ -n "$(scalar "${readme}" "${key}")" ]] || err "${slug}/README.md: missing '${key}'"
    done
    [[ "$(scalar "${readme}" color)" =~ ^#[0-9a-fA-F]{6}$ ]] || err "${slug}/README.md: color must be #rrggbb"
    [[ "$(scalar "${readme}" order)" =~ ^[0-9]+$ ]] || err "${slug}/README.md: order must be a number"
    while IFS= read -r target; do
      [[ -z "${target}" ]] && continue
      [[ "${target}" == "${slug}" ]] && err "${slug}/README.md: hands off to itself"
      [[ -d "${AGENTS_DIR}/${target}" ]] || err "${slug}/README.md: handoff to unknown agent '${target}'"
    done < <(list "${readme}" handoffs)
  fi

  if [[ -f "${dist}" ]]; then
    [[ "$(awk -F': *' '$1 == "name" { print $2; exit }' "${dist}")" == "${slug}" ]] ||
      err "${slug}/distribution.yaml: name must be '${slug}'"
    grep -qE '^hermes_requires: ">=1\.0\.0"$' "${dist}" ||
      err "${slug}/distribution.yaml: hermes_requires must be \">=1.0.0\""
    grep -qE '^version: [0-9]+\.[0-9]+\.[0-9]+' "${dist}" ||
      err "${slug}/distribution.yaml: version must be semver"
  fi

  if [[ -f "${soul}" && -f "${readme}" ]]; then
    name="$(scalar "${readme}" name)"
    [[ "$(head -n 1 "${soul}")" == "# ${name} — "* ]] ||
      err "${slug}/SOUL.md: first line must be '# ${name} — <domain>'"
    body="$(contract "${soul}")"
    if [[ -z "${body}" ]]; then
      err "${slug}/SOUL.md: missing '${CONTRACT_HEADING}'"
    elif [[ -z "${reference_slug}" ]]; then
      reference_slug="${slug}"
      reference_contract="${body}"
    elif [[ "${body}" != "${reference_contract}" ]]; then
      err "${slug}/SOUL.md: '${CONTRACT_HEADING}' differs from ${reference_slug}/SOUL.md"
    fi
  fi
done

if [[ "${errors}" -gt 0 ]]; then
  echo "🔴 ${errors} error(s)"
  exit 1
fi
echo "🟢 agents valid"
