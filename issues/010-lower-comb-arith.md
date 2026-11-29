# 010: Lower `comb` arithmetic, shift and compare ops to `synth`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`, `lowering`
- **Depends on:** #009 `lower-comb-bitwise`
- **References:** `docs/synth_dialect.md (Lowering table)`; `docs/plans/gdsii_flow_workplan.md S-2`

## Context

Adders, multipliers, dividers, shifters and comparators.

## Scope

- [ ] `add`, `sub` and `neg` as ripple-carry and Kogge-Stone (chosen by a pass option).
- [ ] `mul` as an array or a Wallace tree.
- [ ] `div` and `mod` with division by zero defined as all-ones, and that refinement documented.
- [ ] Barrel shifters, and `icmp` with all ten predicates.

## Acceptance criteria

- [ ] The same reference checks as `lower-comb-bitwise`.

## What this unlocks

R2 and R5 can be lowered.
