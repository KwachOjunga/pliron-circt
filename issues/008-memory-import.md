# 008: Import memories as `seq.hlmem` with explicit conflict policies

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `frontend`, `seq`
- **Depends on:** #007 `process-lowering`
- **References:** `docs/plans/gdsii_flow_workplan.md F-6`; `docs/soundness_audit.md C6, C10, M6`

## Context

Array variables with clocked writes are memories. The read-during-write and write-write behaviour must be explicit.

## Scope

- [ ] Detect memory idioms.
- [ ] Add a `write_conflict` policy next to `read_during_write`.
- [ ] Derive both policies from the source process ordering.

## Acceptance criteria

- [ ] R3 imports with the correct policies.

## What this unlocks

Memory lowering (issue `memory-to-flops`) has a precise contract.
