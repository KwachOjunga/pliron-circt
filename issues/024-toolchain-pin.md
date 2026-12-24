# 024: Pin the physical-design toolchain and provide a container

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `infra`, `flow`
- **Depends on:** none
- **References:** `docs/plans/gdsii_flow_workplan.md I-1`; `branch `toolchain-pin` (parked draft)`

## Context

From SDC generation onward the flow needs OpenSTA, OpenROAD-flow-scripts, Magic, Netgen, KLayout and the full sky130 PDK. A draft is parked on branch `toolchain-pin`: `flow/versions.lock` (every tool pinned by digest, checksum or commit), `flow/Containerfile`, `flow/doctor.sh`, Makefile targets and a `flow-image` workflow. The image is roughly 10 GB, so it is built and published in CI, not locally.

## Scope

- [x] Rebase `toolchain-pin` onto `main` and re-check that every pin in `flow/versions.lock` still resolves.
      (The draft was lost, so this was written anew.)
- [x] In the `flow-image` workflow, free runner disk space before building (the default runner has about 14 GB free).
- [x] Slim the image where possible: install only `sky130A` and the `sky130_fd_sc_hd` library with `ciel`.
      (Unpacked from the packages that `ciel` uses, without `ciel` itself.)
- [x] Fix whatever `make flow-doctor` reports in CI: KLayout and `sta` availability, platform paths and the version strings each tool prints.

## Acceptance criteria

- [x] `make flow-doctor` passes inside the image in CI.
- [x] The image is published to GHCR, and a CI job can pull it with `make flow-pull`.

## What this unlocks

SDC checking, place and route, and gate G4 signoff run on one reproducible toolchain.
