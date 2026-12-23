# 013: Add bit-blasting, the strict-AIG pass, structural hashing and constant propagation

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`
- **Depends on:** #011 `lower-comb-arith`, #012 `memory-to-flops`
- **References:** `docs/plans/gdsii_flow_workplan.md S-4`; `docs/synth_dialect.md (Canonical forms)`

## Context

The mapping and AIGER-export contract requires strict-AIG form.

## Scope

- [x] Bit-blast multi-bit `and_inv`.
- [x] Decompose n-ary nodes into 2-input nodes.
- [x] Structural hashing; constant propagation.

## Acceptance criteria

- [x] The passes are idempotent.
- [x] `verify_op` is clean after each pass.

## What this unlocks

AIGER export and technology mapping.
