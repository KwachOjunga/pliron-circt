# 011: Lower `comb` arithmetic, shift and compare ops to `synth`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`, `lowering`
- **Depends on:** #010 `lower-comb-bitwise`
- **References:** `docs/synth_dialect.md (Lowering table)`; `docs/plans/gdsii_flow_workplan.md S-2`

## Context

Adders, multipliers, dividers, shifters and comparators.

## Scope

- [x] `add`, `sub` and `neg` as ripple-carry and Kogge-Stone (chosen by a pass option).
- [x] `mul` as an array or a Wallace tree.
- [x] `div` and `mod` with division by zero defined as all-ones, and that refinement documented.
- [x] Barrel shifters, and `icmp` with all ten predicates.

## Acceptance criteria

- [x] The same reference checks as `lower-comb-bitwise`.

## What this unlocks

R1, R2, R4 and R5 reach `synth` form. R3 still has its memory (issue 012).
