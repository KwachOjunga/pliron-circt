# 037: NLDM timing, incremental STA, gate sizing and buffering

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #036 `tm-delay`
- **References:** `docs/plans/technology_mapping_workplan.md T3-1..T3-6`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [ ] Table interpolation, an incremental timer, drive-strength sizing, fanout buffering and design-rule (DRV) fixing.

## Acceptance criteria

- [ ] Within 5 % of OpenSTA.
- [ ] Zero DRV violations.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
