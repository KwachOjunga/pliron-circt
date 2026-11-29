# 007: Decide between `v-parser` and slang, then integrate the chosen parser

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `frontend`, `decision`
- **Depends on:** #006 `frontend-subset-spec`
- **References:** `docs/plans/gdsii_flow_workplan.md F-2, risk register`

## Context

`v-parser` has not been audited. slang is mature but is C++.

## Scope

- [ ] Parse R1–R5 with `v-parser`, and record what fails.
- [ ] Prototype a slang bridge (JSON AST, or bindings).
- [ ] Write the decision record in `docs/decisions/`.

## Acceptance criteria

- [ ] R1–R5 parse with the chosen frontend.
- [ ] The decision is recorded by day 3 of the flow plan.

## What this unlocks

Elaboration and process lowering have an AST to work from.
