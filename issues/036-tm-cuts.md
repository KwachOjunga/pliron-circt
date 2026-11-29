# 036: Enumerate k-feasible priority cuts with truth tables

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #035 `tm-oracle-harness`
- **References:** `docs/plans/technology_mapping_workplan.md T1-1, T1-2, T1-3`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [ ] Bottom-up cut merging with dominance pruning, C best cuts per node, and incremental truth tables.

## Acceptance criteria

- [ ] Cut sets match a brute-force reference.
- [ ] Runtime is linear in node count.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
