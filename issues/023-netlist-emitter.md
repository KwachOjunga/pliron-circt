# 023: Emit gate-level Verilog from `netlist`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `netlist`, `backend`
- **Depends on:** #022 `ties-buffering`
- **References:** `docs/plans/gdsii_flow_workplan.md N-3`; `docs/netlist_dialect.md (Lowering: out of netlist)`

## Context

The handoff format contains instances and wires only.

## Scope

- [ ] Named port connections; escaped identifiers; buses only on ports; no expressions.

## Acceptance criteria

- [ ] The output passes `verilator --lint-only` with the sky130 cell models.
- [ ] A name-injection test is rejected or escaped (closes the C9 class for this backend).

## What this unlocks

Physical design input.
