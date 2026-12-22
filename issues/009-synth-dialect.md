# 009: Implement the `synth` dialect (`and_inv`, verifiers, form checks)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`, `dialect`
- **Depends on:** none
- **References:** `docs/synth_dialect.md`; `docs/plans/gdsii_flow_workplan.md S-1`

## Context

The spec is written. The dialect is not.

## Scope

- [x] Add `src/synth/` with `synth.and_inv`, its verifiers and canonicalizations.
- [x] Add the form predicates `is_synth_form`, `is_bit_blasted` and `is_strict_aig`.
- [x] Add the ops to `verifier_totality`.

## Acceptance criteria

- [x] Unit tests for every verifier rule and every canonicalization.

## What this unlocks

A target for the `comb` → `synth` lowering.
