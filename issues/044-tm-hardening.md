# 044: Harden the mapper at scale, make it deterministic, and decide on retiring ABC

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #043 `tm-timing-driven`
- **References:** `docs/plans/technology_mapping_workplan.md T7-1..T7-5`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [ ] 10 M-node AIGs, determinism, foundry-library robustness, equivalence proof on every mapping.

## Acceptance criteria

- [ ] Decision record: ABC off by default once the in-house mapper is at least as good on 100 % of the corpus.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
