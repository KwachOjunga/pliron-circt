# 006: Write the supported Verilog/SV frontend subset spec

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `frontend`, `docs`
- **Depends on:** #001 `reference-corpus`
- **References:** `docs/plans/gdsii_flow_workplan.md F-1`

## Context

The import must say exactly which constructs it accepts, and must give a clear error for every other construct.

## Scope

- [ ] Write `docs/frontend_subset.md`: the supported constructs, the rejected constructs and the reason for each, and the 4-state policy (see issue `four-state-policy`).

## Acceptance criteria

- [ ] Reviewed.
- [ ] Every rejected construct has an example and an expected diagnostic.

## What this unlocks

The contract for every frontend issue that follows.
