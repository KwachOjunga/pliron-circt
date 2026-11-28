# 002: Pin the physical-design toolchain and provide a container

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `infra`, `flow`
- **Depends on:** #001 `ci-pre-ci-and-feature-matrix`
- **References:** `docs/plans/gdsii_flow_workplan.md I-1`

## Context

The flow needs exact versions of OpenROAD-flow-scripts, the sky130 PDK, Yosys (for reading the source and `eqy` only), ABC, Verilator, KLayout, Magic and Netgen.

## Scope

- [ ] Add `flow/versions.lock` with a tag or commit for each tool.
- [ ] Add a container definition (`flow/Containerfile`) that installs them.
- [ ] Add `make flow-doctor` to print and check the version of each tool.

## Acceptance criteria

- [ ] `make flow-doctor` passes inside the container.
- [ ] CI can pull the image.

## What this unlocks

Every flow gate (G1–G4) can run reproducibly.
