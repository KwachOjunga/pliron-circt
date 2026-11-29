# 003: Add reference designs R1–R5 with testbenches

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `flow`, `test`
- **Depends on:** #002 `toolchain-pin`
- **References:** `docs/plans/gdsii_flow_workplan.md section 1, I-2`

## Context

Each flow stage needs a fixed corpus to prove progress against.

## Scope

- [ ] Add `designs/R1` (counter) through `designs/R5` (small RV32 datapath), each with `rtl/`, `tb/` and `config.toml` (clock period, top module).
- [ ] Each testbench runs in Verilator, uses random stimulus with a fixed seed, and dumps traces.

## Acceptance criteria

- [ ] `make -C designs sim` passes for R1–R5.
- [ ] The licence of each third-party design is recorded.

## What this unlocks

The corpus every gate runs on.
