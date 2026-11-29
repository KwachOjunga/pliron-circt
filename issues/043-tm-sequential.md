# 043: Sequential and special cells: enable flops, ICGs, scan flops, synchronizers, complex gates

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #042 `tm-sizing-buffering`
- **References:** `docs/plans/technology_mapping_workplan.md T4-1..T4-5`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [ ] Generalize register mapping; clock-gate cells; `dont_touch` synchronizers; XOR, MUX, AOI/OAI and adder cells.

## Acceptance criteria

- [ ] Every register idiom maps to the cheapest legal cell.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
