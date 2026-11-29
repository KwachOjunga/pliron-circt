# 002: Tighten the `seq` state contract: async reset values and memory addressing (audit M5)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `soundness`, `seq`, `design`
- **Depends on:** none
- **References:** `docs/soundness_audit.md M5`; `docs/plans/gdsii_flow_workplan.md C-7`

## Context

An async reset may load a value that is not constant, and memory address widths are never checked.

## Scope

- [ ] `seq.firreg` with an async reset requires a constant `reset_value`.
- [ ] `is_async_reset` must be present.
- [ ] `hlmem_read` and `hlmem_write` addresses must be signless integers with width ≥ ceil(log2(depth)), and the out-of-bounds behaviour must be documented.
- [ ] `hlmem_read` and `hlmem_write` take their memory operand directly from a `seq.hlmem` result, not from a port or any other value, and `!seq.mem` values may not reach `hw.output` (the rest of audit H12; see `docs/type_classes.md`).

## Acceptance criteria

- [ ] New verifier tests for each rule.

## What this unlocks

Register mapping (issue `register-mapping`) can rely on these properties.
