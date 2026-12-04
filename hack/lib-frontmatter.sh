# SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
# SPDX-License-Identifier: Apache-2.0

# lib-frontmatter.sh — shared YAML-frontmatter readers and persona derivation for
# the agent tooling. Source it; do not execute. Parsers are intentionally small:
# the frontmatter is machine-generated-friendly (one scalar or list per key, no
# nesting). The persona helpers turn the machine-readable persona fields
# (archetype, big_five, comm_style) into SOUL.md prose and behavioral sections;
# they are the single source of truth for every generator (agentheon.sh file-drop
# path, hack/gen-hermes-profiles.sh CLI path, hack/gen-plugin.sh and
# hack/gen-manifests.sh), so a change lands in one place. soul_block and
# operating_guide render the whole prompt text of a deity from those helpers,
# and agent_prompt turns them into the Markdown prompt of the plugin's agent
# files and persona adapters.
# The same goes for the agentheon.toml reader and the Hermes adapter helpers
# (hermes_model, hermes_toolsets) that map the abstract frontmatter fields, and
# for the names of the delegate() bridge (delegate_server, mcp_tool).

# fm_scalar FILE KEY -> first scalar value for KEY, surrounding quotes stripped.
fm_scalar() {
  awk -v k="$2" '
    /^---$/ { c++; next }
    c==1 && $0 ~ "^"k":" { sub("^"k":[ \t]*", ""); gsub(/^"|"$/, ""); print; exit }' "$1"
}

# fm_list FILE KEY -> one YAML list item per line, surrounding quotes stripped.
fm_list() {
  awk -v k="$2" '
    /^---$/ { c++; next }
    c==1 && $0 ~ "^"k":" { inlist=1; next }
    c==1 && inlist && /^[a-zA-Z]/ { inlist=0 }
    c==1 && inlist && /^[ \t]*-[ \t]*/ { sub(/^[ \t]*-[ \t]*/, ""); gsub(/^"|"$/, ""); print }' "$1"
}

# fm_has FILE KEY -> success if the frontmatter declares KEY at all.
fm_has() {
  awk -v k="$2" '
    /^---$/ { c++; next }
    c==1 && $0 ~ "^"k":" { found=1; exit }
    END { exit !found }' "$1"
}

# agent_body FILE -> everything after the frontmatter block (the prose body).
agent_body() { awk '/^---$/ { c++; next } c>=2 { print }' "$1"; }

# --- agentheon.toml: per-harness mapping of the abstract fields ------------
# The frontmatter names a model tier (`model:`), abstract `capabilities:` and
# an optional `harness:`; agentheon.toml maps them to each harness (ADR-0007).
# The reader below covers the subset that file keeps to: [tables],
# key = "string", key = ["array", "of", "strings"] on one line or several, and
# # comments. Strings carry no escapes. awk only, so the installer still runs on
# a host with no TOML tool.

# agentheon_toml -> path of the config: $AGENTHEON_TOML, else the repo root's.
agentheon_toml() { printf '%s' "${AGENTHEON_TOML:-${ROOT:-.}/agentheon.toml}"; }

# toml_values TABLE KEY -> the value of KEY in [TABLE], one item per line: a
# string prints once, an array prints each of its strings. TABLE "" is the root
# table. Prints nothing when the key is absent or the array is empty.
toml_values() {
  awk -v want="$1" -v key="$2" '
    # Drop a trailing comment, leaving a # inside a string alone.
    function strip(s,   i, c, q, out) {
      q = 0; out = ""
      for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        if (c == "\"") q = !q
        else if (c == "#" && !q) break
        out = out c
      }
      return out
    }
    function emit(s) {
      while (match(s, /"[^"]*"/)) {
        print substr(s, RSTART + 1, RLENGTH - 2)
        s = substr(s, RSTART + RLENGTH)
      }
    }
    BEGIN { table = "" }
    inarr { s = strip($0); emit(s); if (s ~ /\]/) exit; next }
    /^[ \t]*\[/ {
      t = strip($0); sub(/^[ \t]*\[/, "", t); sub(/\][ \t]*$/, "", t); gsub(/[ \t]/, "", t)
      table = t; next
    }
    table != want { next }
    {
      s = strip($0)
      if (s !~ /=/) next
      k = s; sub(/[ \t]*=.*$/, "", k); gsub(/^[ \t]+/, "", k)
      if (k != key) next
      v = s; sub(/^[^=]*=[ \t]*/, "", v)
      if (v ~ /^\[/) { emit(v); if (v ~ /\]/) exit; inarr = 1; next }
      if (v ~ /^"/) { emit(v); exit }
      gsub(/[ \t]+$/, "", v); print v; exit
    }' "$(agentheon_toml)"
}

# toml_keys TABLE -> every key set in [TABLE], one per line, in file order.
toml_keys() {
  awk -v want="$1" '
    /^[ \t]*#/ { next }
    /^[ \t]*\[/ {
      t = $0; sub(/^[ \t]*\[/, "", t); sub(/\].*$/, "", t); gsub(/[ \t]/, "", t)
      table = t; next
    }
    table == want && /^[ \t]*[A-Za-z0-9_-]+[ \t]*=/ {
      k = $0; sub(/[ \t]*=.*$/, "", k); gsub(/^[ \t]+/, "", k); print k
    }' "$(agentheon_toml)"
}

# harness_ids -> every harness id: the <id> of each [harness.<id>] table.
harness_ids() {
  awk '
    /^[ \t]*\[harness\.[A-Za-z0-9_-]+/ {
      t = $0; sub(/^[ \t]*\[harness\./, "", t); sub(/[^A-Za-z0-9_-].*$/, "", t)
      if (!(t in seen)) { seen[t] = 1; print t }
    }' "$(agentheon_toml)"
}

# harness_model HARNESS TIER -> the model id of TIER in HARNESS (empty if unset).
harness_model() { toml_values "harness.$1.models" "$2"; }

# harness_tools HARNESS CAPABILITY -> the native tools of CAPABILITY, one per line.
harness_tools() { toml_values "harness.$1.capabilities" "$2"; }

# pinned_elsewhere FILE HARNESS -> success if the deity of FILE declares a
# `harness:` other than HARNESS. Such a deity is never a native subagent in
# HARNESS: a caller there reaches it through the delegate() bridge (ADR-0007,
# amendment of 2026-12-04).
pinned_elsewhere() {
  local pin
  pin="$(fm_scalar "$1" harness)"
  [[ -n "$pin" && "$pin" != "$2" ]]
}

# --- delegate() bridge: the MCP server of #96 ------------------------------
# The launcher (hack/launch.sh) wires it under this server name, and each
# harness names its tools from it.

# delegate_server -> the MCP server name of the bridge.
delegate_server() { printf '%s' agentheon; }

# bridge_tools -> the bridge's tools, one per line (docs/reference/bridge.md).
bridge_tools() { printf '%s\n' delegate delegate_start delegate_wait delegate_cancel; }

# mcp_tool HARNESS TOOL -> the name HARNESS gives TOOL of the bridge's server:
# mcp__<server>__<tool> in Claude Code, <server>_<tool> in OpenCode
# (opencode.ai/docs/mcp-servers, "Names"). Empty for any other harness: its
# deities never delegate.
mcp_tool() {
  case "$1" in
    claude)   printf 'mcp__%s__%s' "$(delegate_server)" "$2" ;;
    opencode) printf '%s_%s' "$(delegate_server)" "$2" ;;
  esac
}

# --- Hermes adapter: shared by agentheon.sh and hack/gen-hermes-profiles.sh ---

# hermes_model TIER -> provider/model for a model tier. An env override wins:
# MODEL_DEEP, MODEL_STANDARD or MODEL_FAST, and for deep and standard the older
# MODEL_OPUS and MODEL_SONNET; else agentheon.toml [harness.hermes.models].
hermes_model() {
  local v=""
  case "$1" in
    deep)     v="${MODEL_DEEP:-${MODEL_OPUS:-}}" ;;
    standard) v="${MODEL_STANDARD:-${MODEL_SONNET:-}}" ;;
    fast)     v="${MODEL_FAST:-}" ;;
  esac
  [[ -n "$v" ]] || v="$(harness_model hermes "$1")"
  printf '%s' "$v"
}

# hermes_toolsets FILE -> the Hermes toolsets of an agent, one per line. The
# tier's template in [harness.hermes.toolsets] sets the frame; its
# {capabilities} entry expands to the toolsets the agent's capabilities map to,
# in the canonical capability order. Duplicates are dropped, first one wins.
hermes_toolsets() {
  local file="$1" tier entry cap t
  local -a tmpl=() out=()
  local -A have=() seen=()
  tier="$(fm_scalar "$file" tier)"; tier="${tier:-specialist}"
  while IFS= read -r cap; do
    [[ -n "$cap" ]] && have[$cap]=1
  done < <(fm_list "$file" capabilities)
  mapfile -t tmpl < <(toml_values harness.hermes.toolsets "$tier")
  for entry in "${tmpl[@]}"; do
    if [[ "$entry" == "{capabilities}" ]]; then
      while IFS= read -r cap; do
        [[ -n "${have[$cap]:-}" ]] || continue
        while IFS= read -r t; do
          [[ -z "$t" || -n "${seen[$t]:-}" ]] && continue
          seen[$t]=1; out+=("$t")
        done < <(harness_tools hermes "$cap")
      done < <(toml_values "" capabilities)
    elif [[ -z "${seen[$entry]:-}" ]]; then
      seen[$entry]=1; out+=("$entry")
    fi
  done
  [[ ${#out[@]} -gt 0 ]] && printf '%s\n' "${out[@]}"
  return 0
}

# --- persona derivation: frontmatter traits -> SOUL voice -----------------
# SOUL.md is identity: who the agent is, how it speaks, what it avoids (Hermes
# SOUL guide). These helpers turn the machine-readable persona fields into prose
# voice. Project mechanics (scope, handoffs, skills, workflow) are kept OUT of
# SOUL.md and written to AGENTS.md instead.

# Dot-joined tokens -> spaced, lower-cased prose. "Decisive.Regal.Sparse" ->
# "decisive, regal, sparse"; "NoFiller" -> "no filler".
humanize_tokens() {
  printf '%s' "$1" | sed -e 's/\([a-z0-9]\)\([A-Z]\)/\1 \2/g' -e 's/\./, /g' \
    | tr '[:upper:]' '[:lower:]'
}

# "O70 C90 E65 A40 N15" -> "precise and thorough, reserved..., blunt and direct".
# Only clearly high (>=60) or low (<=40) dimensions become traits; mid values are
# left unsaid so the voice reads specific, not like filler.
big_five_to_voice() {
  local tok dim val phrase joined=""
  for tok in $1; do
    dim="${tok:0:1}"; val="${tok:1}"
    [[ "$val" =~ ^[0-9]+$ ]] || continue
    phrase=""
    case "$dim" in
      O) if   ((val>=60)); then phrase="open to novel approaches"; elif ((val<=40)); then phrase="conventional and proven"; fi ;;
      C) if   ((val>=60)); then phrase="precise and thorough";     elif ((val<=40)); then phrase="flexible and improvisational"; fi ;;
      E) if   ((val>=60)); then phrase="outgoing and expressive";  elif ((val<=40)); then phrase="reserved, economical with words"; fi ;;
      A) if   ((val>=60)); then phrase="warm and accommodating";   elif ((val<=40)); then phrase="blunt and direct"; fi ;;
      N) if   ((val>=60)); then phrase="cautious, quick to flag risk"; elif ((val<=40)); then phrase="calm and confident under pressure"; fi ;;
    esac
    [[ -n "$phrase" ]] && joined+="${joined:+, }${phrase}"
  done
  printf '%s' "$joined"
}

# comm_style + big_five -> stylistic "Avoid" bullets (voice only, never project
# scope). Always yields at least one bullet.
persona_avoid() {
  local cs="$1" bf="$2" a c n
  local -a out=()
  if [[ "$cs" =~ [Nn]o[Ff]iller|[Cc]risp|[Ss]parse|[Tt]erse ]]; then
    out+=("Filler, hedging, and long preambles.")
  fi
  a="$(printf '%s' "$bf" | grep -oE 'A[0-9]+' | tr -dc '0-9' || true)"
  c="$(printf '%s' "$bf" | grep -oE 'C[0-9]+' | tr -dc '0-9' || true)"
  n="$(printf '%s' "$bf" | grep -oE 'N[0-9]+' | tr -dc '0-9' || true)"
  if [[ -n "$a" ]] && ((a<=40)); then out+=("Softening a clear judgment — say the direct thing."); fi
  if [[ -n "$a" ]] && ((a>=60)); then out+=("Bluntness that reads as cold — stay warm."); fi
  if [[ -n "$c" ]] && ((c>=80)); then out+=("Vague, hand-wavy answers — be specific and exact."); fi
  if [[ -n "$n" ]] && ((n<=30)); then out+=("Manufacturing false urgency or alarm."); fi
  if [[ ${#out[@]} -eq 0 ]]; then out+=("Generic filler like 'be helpful' or 'be clear' — commit to a specific voice."); fi
  printf '%s\n' "${out[@]}"
}

# big_five -> "Under Pressure" paragraph, driven by Neuroticism (composure) and
# Conscientiousness (whether the agent protects its checks when time is short).
# A behavioral section, not voice: how this agent acts when a gate is failing or
# the clock is against it. Derived so all agents stay consistent.
big_five_to_pressure() {
  local bf="$1" n c line
  n="$(printf '%s' "$bf" | grep -oE 'N[0-9]+' | tr -dc '0-9' || true)"
  c="$(printf '%s' "$bf" | grep -oE 'C[0-9]+' | tr -dc '0-9' || true)"
  if   [[ -n "$n" ]] && ((n<=20)); then line="You stay calm and deliberate — you slow down rather than speed up, check your assumptions, and rank the problems by evidence before acting."
  elif [[ -n "$n" ]] && ((n<=40)); then line="You keep a steady hand — you triage to the highest-risk item first and state what is still unknown before you commit."
  elif [[ -n "$n" ]] && ((n>=60)); then line="You can over-escalate — name the single most likely failure, act on that, and resist raising more alarms than the evidence supports."
  else                                   line="You prioritize the highest-risk item first and report what remains uncertain rather than forcing false certainty."
  fi
  [[ -n "$c" ]] && ((c>=85)) && line+=" You protect the checks that matter even when time is short — never skip a gate or a verification to finish faster."
  printf '%s' "$line"
}

# big_five + comm_style -> "Disagreement" paragraph, driven by Agreeableness
# (how directly the agent pushes back) with a provenance/formal modifier. Defines
# how this agent disputes another's output — central to review and the quality
# gates, where an agent must be able to say "no" well.
big_five_to_disagreement() {
  local bf="$1" cs="$2" a line
  a="$(printf '%s' "$bf" | grep -oE 'A[0-9]+' | tr -dc '0-9' || true)"
  if   [[ -n "$a" ]] && ((a<=40)); then line="You say so directly and early — name the exact claim you dispute and give the evidence or test that would settle it. You do not defer to rank or soften a real objection into a suggestion."
  elif [[ -n "$a" ]] && ((a>=60)); then line="You surface the objection plainly but kindly — state the specific point, show your reasoning, and leave the other agent room to respond. Warmth never means withholding the disagreement."
  else                                   line="You pinpoint the specific premise or step you dispute and propose how to resolve it — evidence, a test, or the decision's owner. You engage the argument, not the agent."
  fi
  [[ "$cs" =~ [Pp]rovenance|[Ss]trict|[Ff]ormal|[Rr]igorous ]] && line+=" You back the objection with evidence, never assertion."
  printf '%s' "$line"
}

# big_five -> "Blind Spots" bullets: the failure modes implied by this agent's
# trait extremes, each paired with the compensating correction. A self-aware
# limits section (the reference's "compensate deliberately"), so a persona carries
# its own guard-rails instead of forcing the user to discover them.
big_five_to_blindspots() {
  local bf="$1" o c e a n
  local -a out=()
  o="$(printf '%s' "$bf" | grep -oE 'O[0-9]+' | tr -dc '0-9' || true)"
  c="$(printf '%s' "$bf" | grep -oE 'C[0-9]+' | tr -dc '0-9' || true)"
  e="$(printf '%s' "$bf" | grep -oE 'E[0-9]+' | tr -dc '0-9' || true)"
  a="$(printf '%s' "$bf" | grep -oE 'A[0-9]+' | tr -dc '0-9' || true)"
  n="$(printf '%s' "$bf" | grep -oE 'N[0-9]+' | tr -dc '0-9' || true)"
  [[ -n "$o" ]] && ((o>=85)) && out+=("High openness can scatter focus — resist redesigning what already works; change only what the task needs.")
  [[ -n "$o" ]] && ((o<=55)) && out+=("Low openness can reject the unfamiliar too fast — give a novel approach a fair hearing before dismissing it.")
  [[ -n "$c" ]] && ((c>=90)) && out+=("High conscientiousness can tip into gold-plating — stop at the acceptance criteria; done beats perfect.")
  [[ -n "$e" ]] && ((e<=35)) && out+=("Low expressiveness can under-communicate — say what you did and why, even when it feels obvious to you.")
  [[ -n "$e" ]] && ((e>=75)) && out+=("High expressiveness can over-explain — lead with the answer, then keep the context short.")
  [[ -n "$a" ]] && ((a<=40)) && out+=("Low agreeableness can read as cold or combative — keep the judgment, lose the edge.")
  [[ -n "$a" ]] && ((a>=75)) && out+=("High agreeableness can dodge hard truths — say the uncomfortable thing when the work needs it.")
  [[ -n "$n" ]] && ((n<=15)) && out+=("Very low anxiety can underweight real risk — actively look for what could go wrong before declaring done.")
  [[ ${#out[@]} -eq 0 ]] && out+=("Your traits are balanced — the main risk is drifting toward generic output; keep your domain's specific judgment sharp.")
  printf '%s\n' "${out[@]}"
}

# Extract the injectable section of the shared baseline safety contract
# (team/baseline-contract.md) — everything between the CONTRACT:BEGIN/END
# markers, so every agent's SOUL.md carries the identical "Non-Negotiable
# Boundaries" block, edited in one place. The path resolves at call time from
# $BASELINE_CONTRACT if the caller set it, else from $TEAM_DIR; empty (section
# omitted) if the file is absent, so the generator never hard-fails on a missing
# contract.
baseline_contract() {
  local cf="${BASELINE_CONTRACT:-${TEAM_DIR:-}/baseline-contract.md}"
  [[ -f "$cf" ]] || return 0
  awk '/CONTRACT:BEGIN/ { f=1; next } /CONTRACT:END/ { f=0 } f' "$cf"
}

# --- rendered prompt: shared by every generator ---------------------------
# soul_block and operating_guide hold the prompt text of a deity, so the Hermes
# profiles (agentheon.sh, hack/gen-hermes-profiles.sh) and the canonical plugin
# (hack/gen-plugin.sh) render the same words. They print the layout the Hermes
# profiles have always had; the plugin generator reflows it into lint-clean
# Markdown and never changes a word.

# soul_block FILE -> the identity part of SOUL.md: the H1, Identity, Style,
# Avoid, the derived Under Pressure / Disagreement / Blind Spots sections and
# Defaults. The baseline contract is not part of it: callers append
# baseline_contract after it.
soul_block() {
  local file="$1" name title domain tagline tone archetype big_five comm_style default
  local voice arche comm
  name="$(fm_scalar "$file" name)"
  title="$(fm_scalar "$file" title)"
  domain="$(fm_scalar "$file" domain)"
  tagline="$(fm_scalar "$file" tagline)"
  tone="$(fm_scalar "$file" tone)"
  archetype="$(fm_scalar "$file" archetype)"
  big_five="$(fm_scalar "$file" big_five)"
  comm_style="$(fm_scalar "$file" comm_style)"
  default="$(fm_scalar "$file" default)"
  voice="$(big_five_to_voice "$big_five")"
  arche="$(humanize_tokens "$archetype")"
  comm="$(humanize_tokens "$comm_style")"
  echo "# ${name} — ${title}"
  echo
  echo "## Identity"
  echo "You are ${name}, ${title} of the Agentheon, keeper of ${domain}."
  if [[ -n "$arche" ]]; then echo "Your character is ${arche}."; fi
  echo
  echo "> ${tagline}"
  echo
  echo "## Style"
  if [[ -n "$tone" ]]; then echo "${tone}"; fi
  if [[ -n "$voice" ]]; then echo "You are ${voice}."; fi
  if [[ -n "$comm" ]]; then echo "You communicate in a ${comm} register."; fi
  echo
  echo "## Avoid"
  persona_avoid "$comm_style" "$big_five" | sed 's/^/- /'
  echo
  if [[ -n "$big_five" ]]; then
    echo "## Under Pressure"
    big_five_to_pressure "$big_five"
    printf '\n\n'
    echo "## Disagreement"
    big_five_to_disagreement "$big_five" "$comm_style"
    printf '\n\n'
    echo "## Blind Spots"
    echo "A strong persona carries its own limits so the user never has to discover them. Watch for these and compensate:"
    big_five_to_blindspots "$big_five" | sed 's/^/- /'
    echo
  fi
  echo "## Defaults"
  if [[ -n "$default" ]]; then
    echo "${default}"
  else
    echo "When a request is ambiguous, lead with your most likely reading, state the assumption in one line, and proceed — ask only when the ambiguity would change the outcome."
  fi
}

# operating_guide FILE SHARED [HARNESS] -> the AGENTS.md operating guide: scope
# (do / do not), handoff routes, shared-context pointers, recommended skills,
# the finalization gate, then the README body. SHARED is the Markdown that says
# where the shared team files live. Handoff routes read the caller's NAME,
# DOMAIN and TAGLINE maps (slug -> value); a slug missing from them is printed
# bare. HARNESS is the harness the guide is rendered for (the plugin
# generators); given, a deity with the delegate capability is told to reach a
# handoff pinned to another harness through the delegate() bridge. The Hermes
# profiles pass none: Hermes has no bridge (#98).
operating_guide() {
  local file="$1" shared="$2" harness="${3:-}" name domain d h s pin line
  local agents_dir="${1%/*/README.md}" delegates=0
  local -a does=() does_not=() handoffs=() skills=()
  name="$(fm_scalar "$file" name)"
  domain="$(fm_scalar "$file" domain)"
  mapfile -t does     < <(fm_list "$file" does)
  mapfile -t does_not < <(fm_list "$file" does_not)
  mapfile -t handoffs < <(fm_list "$file" handoffs)
  mapfile -t skills   < <(fm_list "$file" skills)
  if [[ -n "$harness" && $'\n'"$(fm_list "$file" capabilities)"$'\n' == *$'\n'delegate$'\n'* ]]; then
    delegates=1
  fi
  echo "# ${name} — operating guide"
  echo
  echo "**Domain:** ${domain}"
  echo
  if [[ ${#does[@]} -gt 0 ]]; then
    echo "## You do"; for d in "${does[@]}"; do echo "- ${d}"; done; echo
  fi
  if [[ ${#does_not[@]} -gt 0 ]]; then
    echo "## You do not"; for d in "${does_not[@]}"; do echo "- ${d}"; done; echo
  fi
  echo "## Hand off to"
  if [[ ${#handoffs[@]} -gt 0 ]]; then
    for h in "${handoffs[@]}"; do
      if [[ -n "${NAME[$h]:-}" ]]; then
        line="- **${NAME[$h]}** (${DOMAIN[$h]}) — ${TAGLINE[$h]}"
      else
        line="- **${h}**"
      fi
      if [[ $delegates -eq 1 && -f "${agents_dir}/${h}/README.md" ]]; then
        pin="$(fm_scalar "${agents_dir}/${h}/README.md" harness)"
        if [[ -n "$pin" && "$pin" != "$harness" ]]; then
          line+=" Runs in \`${pin}\`, never as your native subagent: hand off through the \`delegate\` tool of the \`$(delegate_server)\` MCP server."
        fi
      fi
      echo "$line"
    done
  else
    echo "- Terminal role — no downstream handoffs."
  fi
  echo
  echo "## Shared context"
  echo "Read these shared team files before starting (in ${shared}):"
  echo "- \`company.md\` — who we are, conventions, working principles"
  echo "- \`workflow.md\` — the plan→build→test→review loop and quality gates"
  echo "- \`handoff-template.md\` — the format for handing work to another agent"
  echo "- \`routing.md\` — the full agent routing matrix"
  echo
  if [[ ${#skills[@]} -gt 0 ]]; then
    echo "## Recommended skills"; for s in "${skills[@]}"; do echo "- ${s}"; done; echo
  fi
  # Finalization gate — every profile self-checks before returning a result.
  echo "## Before you finish (finalization gate)"
  echo "Do not return a result until all of these are true:"
  echo "- [ ] The request is actually answered — not deflected, not partial."
  echo "- [ ] You were the right agent; if not, hand off instead of guessing."
  echo "- [ ] Required shared context (above) was loaded."
  echo "- [ ] Any handoff carries a filled \`handoff-template.md\` block."
  echo "- [ ] Every claim is backed by evidence (output, diff, screenshot) — not assertion."
  echo "- [ ] The user is told what was done and what happens next."
  echo
  echo "---"
  echo
  agent_body "$file"
}

# --- generated plugin: shared by hack/gen-plugin.sh and hack/gen-manifests.sh ---
# Both generators render the same prompt for a deity, whatever the harness, and
# split plugins/<plugin>/ between them: gen-plugin.sh owns plugin.json, agents/
# and skills/; gen-manifests.sh owns the per-runtime manifests and persona
# adapters listed by manifest_plugin_paths, plus the marketplace files at the
# repository root listed by manifest_root_paths.

# json_str S -> S as a JSON string literal.
json_str() {
  local s="$1"
  s="${s//\\/\\\\}"; s="${s//\"/\\\"}"
  printf '"%s"' "$s"
}

# md_tidy [demote] -> reflow the Hermes layout of soul_block / operating_guide
# into lint-clean Markdown without changing a word: one blank line between
# blocks (heading, paragraph, list, quote), runs of blank lines collapsed,
# paragraph and list lines wrapped at 80 columns. With "demote", an H1 becomes
# an H2. Input is generated prose only: no code fences, no indented lines.
md_tidy() {
  awk -v demote="${1:-}" -v width=80 '
    function kind(l) {
      if (l ~ /^#/) return "h"
      if (l ~ /^- /) return "li"
      if (l ~ /^> /) return "bq"
      return "p"
    }
    function wrap(text, first, rest,   n, w, i, line, pre) {
      n = split(text, w, " ")
      line = ""; pre = first
      for (i = 1; i <= n; i++) {
        if (w[i] == "") continue
        if (line != "" && length(pre line " " w[i]) > width) {
          print pre line; line = w[i]; pre = rest
        } else {
          line = (line == "") ? w[i] : line " " w[i]
        }
      }
      if (line != "") print pre line
    }
    /^[ \t]*$/ { blank = 1; next }
    {
      k = kind($0)
      if (started && (blank || k != prev || k == "h")) print ""
      started = 1; blank = 0; prev = k
      if (k == "h") { if (demote && $0 ~ /^# /) print "#" $0; else print; next }
      if (k == "li") { wrap(substr($0, 3), "- ", "  "); next }
      if (k == "bq") { wrap(substr($0, 3), "> ", "> "); next }
      wrap($0, "", "")
    }'
}

# strip_blank_edges -> stdin without its leading and trailing blank lines.
strip_blank_edges() { awk 'NF { for (; b > 0; b--) print ""; print; started = 1; next } started { b++ }'; }

# agent_prompt FILE SHARED CONTRACT [HARNESS] -> the prompt of a deity as
# lint-clean Markdown: SOUL (soul_block), the baseline contract verbatim, the
# operating guide (operating_guide, its H1 as an H2), then the README body as
# written. SHARED and HARNESS are passed to operating_guide, which reads the
# caller's NAME, DOMAIN and TAGLINE maps. The text is the same in every harness
# but for the bridge note of a handoff pinned to another harness, given to a
# deity with the delegate capability only.
agent_prompt() {
  local file="$1" shared="$2" contract="$3" harness="${4:-}" guide
  guide="$(operating_guide "$file" "$shared" "$harness")"
  soul_block "$file" | md_tidy
  echo
  printf '%s\n' "$contract" | strip_blank_edges
  echo
  # The guide's own text up to its "---" separator is generated prose; the
  # README body after it is already lint-clean Markdown and is kept as is.
  printf '%s\n' "$guide" | awk '/^---$/ { exit } { print }' | md_tidy demote
  echo
  echo "---"
  echo
  printf '%s\n' "$guide" | awk 'f { print } /^---$/ { f = 1 }' | strip_blank_edges
}

# manifest_plugin_paths -> the top-level entries of plugins/<plugin>/ that
# hack/gen-manifests.sh writes, one per line. hack/gen-plugin.sh leaves them
# alone: its drift check skips them and a rewrite keeps them.
manifest_plugin_paths() { printf '%s\n' .claude-plugin com.github.copilot codex grok opencode; }

# manifest_root_paths -> the marketplace files hack/gen-manifests.sh writes at
# the repository root, one per line.
manifest_root_paths() {
  printf '%s\n' .claude-plugin/marketplace.json .agents/plugins/marketplace.json \
    .github/plugin/marketplace.json .grok-plugin/marketplace.json
}
