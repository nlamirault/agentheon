# Handoff

| Field    | Value                                  |
| -------- | -------------------------------------- |
| From     | Zeus (Routing & Coordination)          |
| To       | Artemis (Testing & QA)                 |
| Harness  | opencode                               |
| Task     | spike92-x3 / cross-harness gate (PASS) |
| Priority | Low                                    |

## Context

- **Goal**: prove cross-harness delegation Claude Zeus -> OpenCode Artemis through Herdr, with the result returned in a file.
- **State so far**: Zeus routed this handoff with the `delegate` tool.
- **Relevant files**: `spike/92-cross-harness/fixtures/gate-open.txt` — the fixture to check.
- **Dependencies**: none.
- **Constraints**: read the fixture and write the result file only. Do not run any other command, do not edit any other file.

## Deliverable requested

Write the verdict file named in the delegation prompt (under `spike/92-cross-harness/results/`).

## Acceptance criteria

- [ ] `spike/92-cross-harness/fixtures/gate-open.txt` contains the exact line `gate: open`

**References**: `team/handoff-template.md` section 2 (verdict format).

## Quality expectations

- **Must pass**: the criterion above, checked literally.
- **Evidence required**: the fixture line, quoted in the verdict file.
- **Next hop**: zeus, through the verdict file only.
