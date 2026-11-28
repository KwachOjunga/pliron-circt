# 001: Run pre-ci in GitHub Actions and add a feature-flag matrix (audit M11)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `infra`, `ci`
- **Depends on:** none
- **References:** `docs/plans/gdsii_flow_workplan.md I-3, I-4`; `docs/soundness_audit.md M11`

## Context

CI runs only `cargo build` and `cargo test`, so lint and format regressions reach `main`, even though `./pre-ci.sh` now passes locally. The `hw`, `comb` and `sv` single-feature builds also fail; the `seq`-only build compiles.

## Scope

- [ ] Change `.github/workflows/rust.yml` to run the same steps as `pre-ci.sh`.
- [ ] Add a matrix job: `--no-default-features --features {hw,comb,seq,sv}`, plus the default features.
- [ ] Fix the cross-module imports that break single-feature builds, or declare the real feature dependencies in `Cargo.toml` (for example `sv = ["hw", "seq"]`).

## Acceptance criteria

- [ ] CI is green for every matrix entry.
- [ ] A deliberately introduced `unwrap()` fails CI.

## What this unlocks

Every later issue merges behind the same gate.
