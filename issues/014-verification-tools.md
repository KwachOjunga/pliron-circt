# 014: Pin the lightweight verification tools: Yosys, ABC, eqy and the sky130 HD cell library

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `infra`, `verification`
- **Depends on:** none
- **References:** `docs/plans/gdsii_flow_workplan.md I-1`; `issue `toolchain-pin``

## Context

AIGER round trips, gates G2 and G3, the Liberty reader and the ABC bridge need Yosys, ABC, `eqy` and the `sky130_fd_sc_hd` Liberty and Verilog cell models, but not the full place-and-route toolchain. These fit in a few hundred MB, so they can be installed locally and in CI without the 10 GB flow image.

## Scope

- [x] Pin Yosys, ABC and `eqy` (for example an OSS CAD Suite release by checksum, or distro packages by version) in a small lock file that `toolchain-pin` later reuses.
- [x] Fetch only the `sky130_fd_sc_hd` Liberty (`.lib`) and Verilog cell models into a cached directory, pinned to the same open_pdks commit as `toolchain-pin`. (The `toolchain-pin` branch no longer exists, so `flow/versions.lock` sets the commit and #024 must follow it.)
- [x] Add a `make verify-tools` check, and install the tools in CI for the jobs that need them.

## Acceptance criteria

- [x] `make verify-tools` passes locally and in CI.
- [x] Total download stays under 1 GB.

## What this unlocks

AIGER, the G2 and G3 equivalence gates and Liberty-driven mapping can run without the flow image.
