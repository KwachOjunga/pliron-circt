# 011: Implement the 4-state → 2-state import policy

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `frontend`, `semantics`
- **Depends on:** #008 `frontend-subset-spec`
- **References:** `docs/plans/gdsii_flow_workplan.md F-5`; `docs/synth_dialect.md (Relationship to 4-state logic)`

## Context

Verilog is 4-state and the core dialects are 2-state.

## Scope

- [ ] Map `x`/`z` in constants to 0, with an `x_assumed` attribute.
- [ ] Expand `casez`/`casex` into masks.
- [ ] Reject `===`, `!==` and reads of undriven nets.

## Acceptance criteria

- [ ] One test per rule.
- [ ] The policy is documented in `frontend_subset.md`.

## What this unlocks

Synthesis optimizations are valid by construction.
