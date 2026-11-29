# 003: Give `hw.module` an output signature and check instances against it (audit M3)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `soundness`, `hw`, `design`
- **Depends on:** none
- **References:** `docs/soundness_audit.md M3`; `docs/plans/gdsii_flow_workplan.md C-3`

## Context

Modules record no outputs. `hw.output` is checked against nothing, and instance types are never checked against the callee.

## Scope

- [ ] Store a `hw.module_type` signature (input and output names and types) on `hw.module` and `hw.module_extern`.
- [ ] Check `hw.output` against it, and add `HasParent<hw.module>`.
- [ ] Resolve `hw.instance` through a symbol table and check its operand and result types.
- [ ] Make `validate_modules` reject duplicate symbols and recursive instantiation, and accept externs.

## Acceptance criteria

- [ ] `validate_modules_rejects_duplicate_symbols` passes.
- [ ] New tests cover instance type mismatch and recursion.

## What this unlocks

Hierarchy can be imported, elaborated and mapped.
