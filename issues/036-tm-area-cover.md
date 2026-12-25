# 036: Area-oriented cover: area flow, exact area and phase assignment

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #035 `tm-matching`
- **References:** `docs/plans/technology_mapping_workplan.md T1-5..T1-8`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [x] Forward and backward cover passes; exact-area recovery; inverter minimization; netlist construction.

## Acceptance criteria

- [ ] Area within 3 % of ABC `amap`. On the same graph the area is 10 % below that of `amap`, as a mean of 33
      circuits. It is 10 % above `amap` after `dch`, which changes the graph. That needs #040.
- [x] G3 passes with the in-house mapper on R1–R5.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
