# 037: Delay-oriented mapping with required times and area recovery

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #036 `tm-area-cover`
- **References:** `docs/plans/technology_mapping_workplan.md T2-1..T2-5`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [x] Arrival and required times; delay-optimal selection; area recovery under timing; register boundaries.

## Acceptance criteria

- [ ] Delay equal to ABC `map`; area within 2 %. On the same graph the delay is 3 % above that of `map` and the area
      1 % below it, as a mean of 36 circuits. Against `map` after `dch`, which changes the graph, the delay is 21 %
      above and the area 7 % above. That needs #040, and delays that know the load (#038).

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
