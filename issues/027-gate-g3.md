# 027: G3: prove the mapped netlist equivalent to `synth` and to the source

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `verification`, `ci`
- **Depends on:** #026 `netlist-emitter`, #020 `gate-g2`
- **References:** `docs/plans/gdsii_flow_workplan.md N-4`

## Context

Mapping must be proven, not trusted.

## Scope

- [ ] Expand the netlist back to `synth` through the cell function regions and run `cec` against the pre-mapping AIG.
- [ ] Run Yosys `eqy` on the source against the emitted netlist, using the cell models.

## Acceptance criteria

- [ ] G3 passes for R1–R5.

## What this unlocks

Physical design may start.
