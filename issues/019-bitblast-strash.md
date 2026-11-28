# 019: Add bit-blasting, the strict-AIG pass, structural hashing and constant propagation

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`
- **Depends on:** #017 `lower-comb-arith`, #018 `memory-to-flops`
- **References:** `docs/plans/gdsii_flow_workplan.md S-4`; `docs/synth_dialect.md (Canonical forms)`

## Context

The mapping and AIGER-export contract requires strict-AIG form.

## Scope

- [ ] Bit-blast multi-bit `and_inv`.
- [ ] Decompose n-ary nodes into 2-input nodes.
- [ ] Structural hashing; constant propagation.

## Acceptance criteria

- [ ] The passes are idempotent.
- [ ] `verify_op` is clean after each pass.

## What this unlocks

AIGER export and technology mapping.
