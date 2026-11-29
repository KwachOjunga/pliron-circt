# 006: Make combinational-cycle detection an iterative, interface-based module verifier (audit H4, H6)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `soundness`, `comb`
- **Depends on:** #004 `type-classification`
- **References:** `docs/soundness_audit.md H4, H6`; `docs/plans/gdsii_flow_workplan.md C-4`

## Context

`check_comb_cycles` is private dead code. It classifies ops by name, misses `hw.wire` and more, and recurses.

## Scope

- [ ] Add a `CombinationalInterface` (or a `StateBoundary` marker) implemented by every op.
- [ ] Rewrite the cycle detection iteratively, with an explicit stack.
- [ ] Run it from the `hw.module` verifier, or from `validate_module`.

## Acceptance criteria

- [ ] `detects_loop_through_hw_wire` passes.
- [ ] A 100 000-op chain is checked without a stack overflow.

## What this unlocks

Latch and loop errors are caught at import, before synthesis.
