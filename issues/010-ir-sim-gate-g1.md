# 010: Build an IR cycle simulator and the G1 co-simulation gate

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `verification`, `ci`
- **Depends on:** #008 `process-lowering`, #009 `memory-import`
- **References:** `docs/plans/gdsii_flow_workplan.md F-7, section 4`

## Context

The first proof that import preserves behaviour.

## Scope

- [ ] Add `tools/irsim`: a cycle stepper over `comb::eval` and the `seq` semantics.
- [ ] Co-simulate it against Verilator on the original RTL with random stimulus, 10^5 cycles per design.
- [ ] Add the `G1` CI job.

## Acceptance criteria

- [ ] G1 passes for R1–R5.

## What this unlocks

Synthesis work on a design may start once that design passes G1.
