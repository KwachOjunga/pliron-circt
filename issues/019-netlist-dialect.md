# 019: Implement the `netlist` dialect

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `netlist`, `dialect`
- **Depends on:** #011 `synth-dialect`
- **References:** `docs/netlist_dialect.md`; `docs/plans/gdsii_flow_workplan.md N-1`

## Context

The spec is written. The dialect is not.

## Scope

- [ ] Add `netlist.library`, `cell_def`, `cell`, `tie` and `yield`, with their verifiers.
- [ ] Add the 'fully mapped' check.

## Acceptance criteria

- [ ] Unit tests for every verifier rule.

## What this unlocks

A target for mapping.
