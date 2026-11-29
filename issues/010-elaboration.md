# 010: Elaborate parameters and generate blocks, and flatten hierarchy (v1)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `frontend`
- **Depends on:** #009 `parser-decision`, #005 `module-signatures`
- **References:** `docs/plans/gdsii_flow_workplan.md F-3`

## Context

Real RTL is parameterized and hierarchical.

## Scope

- [ ] Evaluate parameters to constants.
- [ ] Unroll generate-for and resolve generate-if.
- [ ] Flatten instances. Keep each instance path as an `origin` location on the ops it produced.

## Acceptance criteria

- [ ] R5 elaborates with no symbolic parameters left.

## What this unlocks

Process lowering sees plain, flat modules.
