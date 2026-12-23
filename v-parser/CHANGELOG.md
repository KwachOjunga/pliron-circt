# Unreleased (v0.2.0)

A rewrite. `v-parser` now imports the synthesizable subset defined in
`docs/frontend_subset.md` into `hw`, `comb` and `seq`, through a parallel
pipeline on `sv-parser`. It replaces the old `SvModuleLowerer`, which emitted
`sv` ops and could produce wrong IR without any error.

## Breaking

  - The old lowerer (`core.rs`), `parse_sv_module` and `utils.rs` are removed.
    Use `driver::compile_sources` (in memory) or `driver::run_pipeline` (files),
    which return a `DriverResult` with the emitted modules and the
    diagnostics.
  - The output is `hw` + `comb` + `seq`, not `sv` ops.
  - Clock and reset ports are found from how they are used (`posedge`, reset
    tests, a declared synchronous reset), not from names such as `clk` or
    `rst`.

## Added

  - FE410: a declared synchronous reset that a process of the top module reads
    anywhere but in its outermost `if` is now an error. It used to become
    ordinary logic without a message.
  - **Pipeline** (`driver.rs`, `passes/`):
    - command line and `-f` file lists;
    - file loading;
    - parallel parsing into a plain AST;
    - definition resolution by file priority;
    - top selection, `-y` library loading and recursion check (FE605);
    - parallel elaboration of each (module, parameter values) specialization;
    - link and flatten;
    - emission and verification.
  - **Language** (`elab.rs`, `link.rs`):
    - parameters and parameter overrides, generate `for`/`if`/`case`,
      typedefs and enums;
    - IEEE 1800-2017 §11.6/§11.8 widths and signedness;
    - the 4-state policy (an `x` chosen as 0 is marked `x_assumed`);
    - `always_comb` lowered to mux trees, with latch checks;
    - `always_ff` lowered to `seq.compreg` / `seq.firreg`, with synchronous and
      asynchronous resets;
    - `case`, `casez` and `casex` with first-match semantics;
    - arrays of registers, and memories as `seq.hlmem` (read-first,
      last-wins);
    - instances, flattened by default.
  - **Literals** of any width with 4-state digits (`lit.rs`). A value that
    does not fit its size is an error (FE702), never a silent 0.
  - **Parser corrections** (`syntax.rs`): IEEE operator precedence (which
    `sv-parser` does not apply), and fixes for its parse ambiguities (bare
    names read as calls, `T x;` read as a user nettype, parameter values read
    as types).
  - **Diagnostics** with stable FE codes and `file:line:column`, for every
    construct outside the subset. All the errors of a pass are reported,
    sorted by location.
  - **Command line:** `--config` (a design `config.toml`), `--clock`,
    `--reset`, `--reset-kind`, `--reset-polarity`, `--single-unit`,
    `--threads`, `--perf`, `--stats`, `-o`.
  - `--keep-hierarchy`: one `hw.module` per module specialization, connected
    by `hw.instance`, instead of one flattened module.
  - `--format compact`: one short line per op (`print.rs`).
  - `sim.rs`: a cycle simulator for the elaborated design, used to compare
    the import with Verilator.
  - Runnable examples in `examples/`.

## Fixed

Each of these was wrong in the old lowerer, without any error:

  - literals that did not parse became 0, and widths were capped at 64 bits;
  - non-literal range bounds (`[WIDTH-1:0]`) became one bit;
  - only the first statement of a process was kept;
  - outputs driven by a process or an instance became the constant 0;
  - operator precedence was wrong;
  - the reset of an `always_ff` with an `if` but no reset edge was misread or
    rejected;
  - errors had no location.

## Build and tests

  - `v-parser` is a workspace member, built, linted and tested by `pre-ci.sh`.
  - The pass that shared `sv-parser` trees across threads (compile error
    E0275) is replaced: each parse task converts its own tree to the AST.
  - The file loader no longer uses `unsafe` memory mapping.
  - **Tests:**
    - one rejection test per FE code, plus semantic tests;
    - R1–R5 import and, with Verilator installed, match Verilator's trace of
      the original RTL on every cycle;
    - the examples, the compact printer and `--keep-hierarchy`.
  - The stale `sv` dialect tests are removed.

## Known limitations

See `v-parser/README.md`, "Limitations": open decisions D1–D3, the v1 limits,
and the constructs outside the subset.
