# Handoff

| Field    | Value                              |
| -------- | ---------------------------------- |
| From     | Zeus (Routing & Coordination)      |
| To       | Artemis (Testing & QA)             |
| Harness  | codex-exec                         |
| Task     | spike102-x1e / headless Codex gate |
| Priority | Low                                |

## Context

- **Goal**: prove Claude Zeus -> headless Codex (codex exec) Artemis through Herdr Core, result returned in a file.
- **State so far**: Zeus routed this handoff with the `delegate` tool.
- **Relevant files**: `spike/102-interactive-long/fixtures/gate-open.txt` — the fixture to check.
- **Dependencies**: none.
- **Constraints**: read the fixture and write the result file only. Do not run any other command, do not edit any other file.

## Deliverable requested

Write the verdict file named in the delegation prompt (under `spike/102-interactive-long/results/`).

## Acceptance criteria

- [ ] `spike/102-interactive-long/fixtures/gate-open.txt` contains the exact line `gate: open`

**References**: `team/handoff-template.md` section 2 (verdict format).

## Quality expectations

- **Must pass**: every criterion above, checked literally.
- **Evidence required**: the fixture line (and the long task's last line, if any), quoted in the verdict file.
- **Next hop**: zeus, through the verdict file only.
