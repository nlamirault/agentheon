# Handoff

| Field    | Value                              |
| -------- | ---------------------------------- |
| From     | Zeus (Routing & Coordination)      |
| To       | Hera (Operations & Delivery)       |
| Harness  | opencode                           |
| Task     | spike92-o2 / two-level native gate |
| Priority | Low                                |

## Context

- **Goal**: prove two-level native delegation Zeus -> Hera -> Artemis in OpenCode.
- **State so far**: nothing; this is the first hop.
- **Relevant files**: `spike/92-cross-harness/fixtures/gate-open.txt` — the fixture to check.
- **Dependencies**: none.
- **Constraints**: Hera delegates to Artemis; Artemis only reads the fixture and writes the result file.

## Deliverable requested

Artemis writes the verdict file `spike/92-cross-harness/results/o2-opencode-native.result.md`.

## Acceptance criteria

- [ ] `spike/92-cross-harness/fixtures/gate-open.txt` contains the exact line `gate: open`

**References**: `team/handoff-template.md` section 2 (verdict format).

## Quality expectations

- **Must pass**: the criterion above, checked literally.
- **Evidence required**: the fixture line, quoted in the verdict file.
- **Next hop**: zeus, through the verdict file and a one-line reply.
