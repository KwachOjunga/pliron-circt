# 012: Lower `seq.hlmem` to flops that implement its policies

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `synth`, `seq`
- **Depends on:** #006 `memory-import`, #010 `lower-comb-bitwise`
- **References:** `docs/plans/gdsii_flow_workplan.md S-3`

## Context

Version 1 implements memories as flops.

## Scope

- [x] Build registers, a write decoder and a read mux.
- [x] Implement `read_during_write` and `write_conflict` explicitly.
- [x] Add a macro-instance stub path for later.

## Acceptance criteria

- [x] R3 through flops matches G1 traces.

## What this unlocks

Every corpus design can reach `synth` form.
