# 023: G3: prove the mapped netlist equivalent to `synth` and to the source

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `verification`, `ci`
- **Depends on:** #022 `netlist-emitter`, #016 `gate-g2`
- **References:** `docs/plans/gdsii_flow_workplan.md N-4`

## Context

Mapping must be proven, not trusted.

## Scope

- [x] Expand the netlist back to `synth` through the cell function regions and run `cec` against the pre-mapping AIG.
- [x] Run Yosys `eqy` on the source against the emitted netlist, using the cell models.
      (Done with the equations of G2 instead of `eqy`, see `docs/netlist_dialect.md`, "Gate G3".)

## Acceptance criteria

- [x] G3 passes for R1–R5.

## What this unlocks

Physical design may start.
