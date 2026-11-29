# 008: Extend fuzzing to structured IR, the frontend and the backends

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `test`, `fuzzing`
- **Depends on:** #007 `ir-sim-gate-g1`
- **References:** `docs/testing.md`; `fuzz/`; `docs/soundness_audit.md (Other audits worth running: 9, 10)`; `docs/plans/industrial_scale_workplan.md P9-3`

## Context

Two cargo-fuzz targets exist and run locally (`scripts/fuzz.sh`): `parse_verify` (parsed text never panics the verifiers) and `eval_diff` (`comb` evaluation matches a `u128` reference). The targets below need parts of the project that come with the frontend and the IR simulator.

## Scope

- [ ] **Structured IR generation:** use the `arbitrary` crate to build random but well-typed `hw`/`comb`/`seq` modules (respecting type classes, signatures and the no-cycle rule), so fuzzing reaches deep verifier and pass logic instead of failing at the parser.
- [ ] **Canonicalization equivalence:** for generated modules, check that `canonicalize_block` keeps the module verifying and that `comb::eval` (and later `tools/irsim`) gives the same outputs before and after.
- [ ] **Lowering and printing:** generated modules through `lower_module` and `render_module` must not panic, and the output size must grow at most linearly with the op count (the H10 class). Enable this once the printer issue lands, so known open findings do not drown new ones.
- [ ] **Frontend:** fuzz the chosen Verilog parser and importer (issue `parser-decision`) with grammar-aware input, seeded from `designs/R1`-`R5`: import must not panic, and imported IR must verify or report an error.
- [ ] **Upstream:** report the pliron Unicode-identifier crash (`fuzz/known-upstream/`) and drop the ASCII filter in `parse_verify` once a fixed pliron is used.
- [ ] **Optional:** a time-boxed fuzz job (for example two minutes per target) in CI, or `proptest` versions of the properties that run on the stable toolchain inside `cargo test`.

## Acceptance criteria

- [ ] Each new target runs for 10 minutes locally with no crash, or every crash it finds has a regression test.
- [ ] `docs/testing.md` lists the new targets.

## What this unlocks

Fuzzing covers the whole pipeline (frontend, passes, backends), not only parsing and constant evaluation.
