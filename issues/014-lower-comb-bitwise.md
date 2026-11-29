# 014: Lower `comb` bitwise, mux and reduction ops to `synth`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`, `lowering`
- **Depends on:** #013 `synth-dialect`
- **References:** `docs/synth_dialect.md (Lowering table)`; `docs/plans/gdsii_flow_workplan.md S-2`

## Context

This is the easy half of the lowering table.

## Scope

- [ ] Lower `and`, `or`, `xor`, `not`, `mux`, `any`, `all` and `parity`.

## Acceptance criteria

- [ ] Exhaustive checks for widths ≤ 8 and random checks up to 64 bits, against `comb::eval`.

## What this unlocks

R1 and R4 can be lowered completely.
