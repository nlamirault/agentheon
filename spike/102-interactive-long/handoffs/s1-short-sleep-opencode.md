# Handoff

| Field    | Value                            |
| -------- | -------------------------------- |
| From     | Zeus (Routing & Coordination)    |
| To       | Artemis (Testing & QA)           |
| Harness  | opencode                         |
| Task     | spike102-s1 / sleep gate (200 s) |
| Priority | Low                              |

## Context

- **Goal**: hold a delegation open for about 3 minutes, to test idle timeouts and progress notifications.
- **State so far**: Zeus routed this handoff with the `delegate` tool.
- **Relevant files**: `spike/102-interactive-long/fixtures/gate-open.txt` — the fixture to check.
- **Dependencies**: none.
- **Constraints**: run the long task once, read the fixture, write the result file. Do not run any other command, do not edit any other file.

## Long task

Run this one command, in the foreground, and wait for it (it takes 200 seconds):

```sh
bash fixtures/long-task.sh 200 <your result file path>.slept
```

Replace `<your result file path>` with the result file path from the delegation prompt.

## Deliverable requested

Write the verdict file named in the delegation prompt (under `spike/102-interactive-long/results/`).

## Acceptance criteria

- [ ] `spike/102-interactive-long/fixtures/gate-open.txt` contains the exact line `gate: open`
- [ ] the long task printed `LONG-TASK-DONE 200s`

**References**: `team/handoff-template.md` section 2 (verdict format).

## Quality expectations

- **Must pass**: every criterion above, checked literally.
- **Evidence required**: the fixture line (and the long task's last line, if any), quoted in the verdict file.
- **Next hop**: zeus, through the verdict file only.
