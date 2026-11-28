# 036: Extend the Liberty model with timing tables and truth tables, and add an NPN library

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #035 `m1-release`
- **References:** `docs/plans/technology_mapping_workplan.md T0-1, T0-2, T0-3`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [ ] NLDM tables and pin capacitance.
- [ ] A `TruthTable` type for k ≤ 16, and exact NPN canonical form for k ≤ 6.
- [ ] Gate-set preprocessing (`npn_class` → matches).

## Acceptance criteria

- [ ] The NPN class count for k = 4 is 222.
- [ ] Every library cell is reachable through its own NPN class.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
