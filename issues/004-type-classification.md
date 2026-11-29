# 004: Add a type-classification interface and stop clock, reset and memory laundering (audit H5, H8, H12)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `soundness`, `design`
- **Depends on:** none
- **References:** `docs/soundness_audit.md H5, H8, H12`; `docs/plans/gdsii_flow_workplan.md C-2`; `docs/synth_dialect.md (Type system)`

## Context

Clocks, resets and memory handles can be turned into data, and data into clocks, through `bitcast`, `slice`, unions, `constant`, `mux` and registers.

## Scope

- [ ] Write a short design note on the classes: data, clock, reset, storage, reference.
- [ ] Add a `TypeClass` type interface and implement it on every hw, seq and builtin type.
- [ ] Allow only data types in width-reinterpreting ops and in `comb`, `hw.wire` and aggregates, unless the design note allows otherwise.
- [ ] Treat an unknown bitwidth as an error, not as a skipped check.

## Acceptance criteria

- [ ] The H5, H8 and H12 tests pass.

## What this unlocks

`synth` can state its 'data types only' rule as one interface check.
