# 012: Lower `always` processes into `comb` and `seq`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `frontend`, `core`
- **Depends on:** #010 `elaboration`, #011 `four-state-policy`, #007 `seq-contract`, #006 `cycle-verifier`
- **References:** `docs/plans/gdsii_flow_workplan.md F-4`

## Context

Processes with blocking and nonblocking assignments must become dataflow and registers.

## Scope

- [ ] `always_comb` / `always @*` become SSA mux trees.
- [ ] `always_ff` becomes `seq.firreg` / `seq.compreg`, with reset priority and polarity extracted.
- [ ] An incomplete assignment in combinational code (an inferred latch) is an error that names the variable.

## Acceptance criteria

- [ ] R1–R4 lower and verify.
- [ ] Latch tests give errors that name the variable.

## What this unlocks

The first full Verilog → core IR path.
