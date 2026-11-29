# 019: Write and read AIGER for `synth`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`, `interop`
- **Depends on:** #017 `bitblast-strash`, #018 `verification-tools`
- **References:** `docs/plans/gdsii_flow_workplan.md S-5`

## Context

AIGER is the interchange format for ABC and for equivalence checkers.

## Scope

- [ ] Binary AIGER writer and reader, with latches and initial values.
- [ ] Map registers to latches with their reset folded into the next-state function (for checking only).

## Acceptance criteria

- [ ] A round trip gives the same structure.
- [ ] ABC reads the output.

## What this unlocks

G2, and the ABC mapping bridge.
