# 034: Gate-level simulation with SDF back-annotation

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `verification`, `flow`
- **Depends on:** #033 `gate-g4`
- **References:** `docs/plans/gdsii_flow_workplan.md P-6`

## Context

A dynamic cross-check of the final netlist with real delays.

## Scope

- [ ] Simulate in 2-state mode against the RTL testbench.

## Acceptance criteria

- [ ] Traces match RTL for R1–R4.

## What this unlocks

Confidence that formal and dynamic views agree.
