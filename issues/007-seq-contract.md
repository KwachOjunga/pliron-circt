# 007: Tighten the `seq` state contract: async reset values and memory addressing (audit M5)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `soundness`, `seq`, `design`
- **Depends on:** #004 `type-classification`
- **References:** `docs/soundness_audit.md M5`; `docs/plans/gdsii_flow_workplan.md C-7`

## Context

An async reset may load a value that is not constant, and memory address widths are never checked.

## Scope

- [ ] `seq.firreg` with an async reset requires a constant `reset_value`.
- [ ] `is_async_reset` must be present.
- [ ] `hlmem_read` and `hlmem_write` addresses must be signless integers with width ≥ ceil(log2(depth)), and the out-of-bounds behaviour must be documented.

## Acceptance criteria

- [ ] New verifier tests for each rule.

## What this unlocks

Register mapping (issue `register-mapping`) can rely on these properties.
