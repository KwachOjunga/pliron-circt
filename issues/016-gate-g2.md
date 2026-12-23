# 016: G2: prove `synth` equivalent to the source RTL

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `verification`, `ci`
- **Depends on:** #015 `aiger-io`, #007 `ir-sim-gate-g1`
- **References:** `docs/plans/gdsii_flow_workplan.md S-6, section 4`

## Context

Prove the whole frontend and synthesis lowering formally.

## Scope

- [x] Run ABC `cec` (or Yosys `eqy`) on the source read by Yosys against our AIGER, with registers matched. (By a refinement map, because R3 has other registers than its source.)
- [x] Add the `G2` CI job.

## Acceptance criteria

- [x] G2 passes for R1–R5.

## What this unlocks

Mapping work may start.
