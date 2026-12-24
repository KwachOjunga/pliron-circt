# 038: NLDM timing, incremental STA, gate sizing and buffering

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #037 `tm-delay`
- **References:** `docs/plans/technology_mapping_workplan.md T3-1..T3-6`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [x] Table interpolation, an incremental timer, drive-strength sizing, fanout buffering and design-rule (DRV) fixing.

## Acceptance criteria

- [ ] Within 5 % of OpenSTA. The test is `opensta_agrees_on_r1` to `r5`, which only runs in CI. ABC gives the same
      delay to 0.01 ps.
- [ ] Zero DRV violations. By our timer there are none on R1–R5 and ISCAS'85. OpenSTA checks R1–R5 in CI.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
