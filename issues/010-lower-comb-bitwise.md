# 010: Lower `comb` bitwise, mux and reduction ops to `synth`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`, `lowering`
- **Depends on:** #009 `synth-dialect`
- **References:** `docs/synth_dialect.md (Lowering table)`; `docs/plans/gdsii_flow_workplan.md S-2`

## Context

This is the easy half of the lowering table.

## Scope

- [x] Lower `and`, `or`, `xor`, `not`, `mux`, `any`, `all` and `parity`.

## Acceptance criteria

- [x] Exhaustive checks for widths ≤ 8 and random checks up to 64 bits, against `comb::eval`.

## What this unlocks

The control logic of every design. No design is complete yet: R1 still has an
`add`, and R4 has `add`, `icmp` and shifts, which are issue 011.
