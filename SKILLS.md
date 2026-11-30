---
name: "sv-frontend-mold-style"
description: "Design and implement the pliron-circt SystemVerilog front-end (v-parser) as a mold-style parallel pipeline that imports SV into the hw, comb and seq dialects. Use for any v-parser, SV-to-IR or front-end performance work."
---

# SystemVerilog front-end, built the way mold is built

This skill covers work on the SystemVerilog front-end that lives in the `v-parser` crate of
`pliron-circt`. The goal has two halves and both matter:

1. Correctness: every construct we accept has exactly the meaning that
   `docs/frontend_subset.md` gives it, as verified IR in the `hw`, `comb` and `seq` dialects,
   and every other construct is rejected with a located FE-coded error. Nothing is dropped
   silently.
2. Capacity: the front-end is structured like the mold linker, so a design of thousands of
   files is ingested in a handful of flat, data-parallel passes instead of a recursive walk
   that touches one module at a time.

Facts in this file were checked against the `bin-parser` branch (pliron 0.18.0,
sv-parser 0.13.5) and mold 3.0.0. Both projects move. When the code and this file disagree,
the code wins, and you should say so in your report.

## Read before you write

In the repository, in this order:

- `AGENTS.md`. The dialect design rules. Binding for anything that adds or changes an op.
- `docs/frontend_subset.md`. **The language contract**: what is accepted, what it means,
  what is rejected and with which code. Every front-end change implements part of it, and a
  change that widens the subset updates it in the same change.
- `docs/systemverilog_parser_specification.md`. How `v-parser` is built and where it stands
  against the contract.
- `docs/pliron_hardware_ir_constraints.md`. What pliron allows and forbids.
- `docs/seq_dialect.md`, `docs/comb_dialect.md`, `docs/type_classes.md`. The op contracts the
  import targets.
- `v-parser/src/`: `driver.rs` (the pipeline), `syntax.rs` (the only `sv-parser` user),
  `elab.rs` (the language rules), `link.rs`, `graph.rs`, `passes/pass7_emit.rs`.

For names, `src/*/ops.rs` is the only authority.

For mold, read `common/concurrent_map.rs`, `common/worker_local.rs`, `common/parallel.rs`,
`common/mapped_file.rs`, `common/perf.rs`, `elf/driver.rs` and `elf/passes.rs`, plus the paper
"mold: A Massively Parallel Linker". mold's code is a reference for structure, not something
to port line by line.

## Constraints that shape the whole design

These are not preferences. Each one was verified in source.

- A pliron `Context` is `Send` but not `Sync`. Its arenas are `SlotMap<_, RefCell<T>>` and
  builders take `&mut Context`. So IR construction has exactly one writer. All parallelism
  must happen before the first op is created, on plain data that does not mention `Context`.
- Types, ops and attributes are owned by the `Context`. A `TypeHandle` or `Ptr<Operation>`
  from one context means nothing in another, so "build per-thread contexts and merge" is not
  an option.
- Call `register_all(&mut ctx)` before building anything.
- Attribute dictionary keys are globally unique across op definitions. A new op needs
  op-prefixed keys or registration panics.
- Op names have one dialect separator. `seq.hlmem_read`, not `seq.hlmem.read`.
- `hw.module` is a graph region. Operation order is for printing, not scheduling. Do not
  encode source order as meaning.
- `sv-parser`'s `SyntaxTree` is not `Sync`: sharing trees across rayon tasks does not
  compile (E0275). Convert each tree to the plain AST inside the task that parsed it.
- `sv-parser` applies no operator precedence and has several ambiguities (a bare name parses
  as a no-argument call, `T x;` as a user nettype net). `syntax.rs` undoes them.
- Resolve all values, types and metadata before the mutable borrow that creates an op.
- A constructor building an op proves nothing. Only `verify` plus `hw::validation` do.

## How mold maps onto this problem

| mold | This front-end |
| --- | --- |
| Object file | One SystemVerilog compilation unit (normally one source file) |
| Archive member, loaded lazily | Library file found through `-y` / `-v`, loaded only if referenced |
| Global symbol | A definition name: module, interface, program, primitive, package |
| Undefined symbol | An instantiated module name, an imported package name |
| Symbol resolution by file priority | Pick the defining file for each name by command-line order |
| `mark_live_objects` | Reachability from the top module(s) |
| Mergeable string / ICF dedup | Unique (module, parameter values) specialisations |
| Output chunks sized, then written in parallel | Lowering plans built in parallel, then emitted |
| Writing the output file | Emitting IR into the single `Context` |

The mold habits to copy:

- The driver is a flat list of named passes over `Vec`s. Each pass is one `par_iter` with a
  timer around it. No pass recurses into another.
- Inputs are read once and leaked to `'static` (mold maps them), so no lifetimes thread through the
  data structures and nothing is reference counted.
- Things are referred to by dense `u32` ids (`FileId`, `DefId`, `ModuleId`, `ExprId`), never
  by `Rc`, `Arc` or borrowed pointers. Ids make tables shareable and results reproducible.
- Count first, then allocate once. mold sizes its concurrent map from a HyperLogLog
  estimate and the map aborts if it fills up, because it never resizes.
- Hot paths take no locks. Use atomics for flags and "lowest priority wins" slots, and
  per-worker scratch (`WorkerLocal` pattern: one cache-line-aligned slot per rayon worker,
  fetched once per file, not once per token).
- Output is independent of thread scheduling. Ties are broken by file priority and offset,
  never by who got there first.
- Thread count defaults to available cores capped at 32, overridable. mold found it stops
  scaling past that. Measure before raising it.
- Timers and counters are built in from day one (`--perf`, `--stats`).

## The pipeline

`v-parser/src/driver.rs` runs these in order. Passes 1–6b never touch `Context`.

1. **Command line.** Source files, `-f` lists, `+incdir`, `+define`, `-y`/`-v`, `--top`,
   `--config`, `--threads`. Each file gets a priority equal to its position.
2. **Load.** Read every file once and leak it to `'static`.
3. **Parse, in parallel per file.** Preprocess and parse with `sv-parser`, convert the CST to
   the plain `ast` (re-parsing operator chains with IEEE precedence), report FE1xx/FE2xx/FE7xx
   rejections, drop the CST. `--single-unit` parses serially and carries `` `define `` state.
4. **Resolve.** One definition table; collisions are decided by priority, never by timing.
5. **Liveness.** Choose the top (FE603), walk instantiation edges, load `-y` libraries on
   demand, reject recursion (FE605).
6. **Elaborate, in parallel waves.** Each (module, parameter values) specialization becomes a
   `graph::Spec`: a dataflow graph of `comb`-equivalent ops with explicit widths, variables
   with one driver each, registers with their reset contract, memories, instances. Each wave
   yields the next wave's specializations; results merge in key-index order.
6b. **Link.** Signal kinds flow up through instance ports (a port is a clock if it reaches a
   `posedge`), design checks (FE302, FE40x), flattening with instance paths, the
   combinational-loop check (FE303).
7. **Emit, serial, one `Context`.** A direct translation of the flat plan: one op per node, a
   named `hw.wire` per variable, `seq.compreg`/`seq.firreg`/`seq.hlmem*`, `hw.output`.
8. **Verify.** `verify_op` and `validate_module`; sort diagnostics.

The pipeline stops after the first pass that reports an error.

## What a construct resolves to

`docs/frontend_subset.md` is the table. The import emits `hw` + `comb` + `seq` directly:
the `sv` dialect is the emission layer for printing SystemVerilog, not an import target.
When a construct has no op that carries its meaning, stop and propose the op under the
`AGENTS.md` rules (decisions D1–D3 in the contract are examples). Do not approximate it with
a nearby op and do not stash semantics in a free-form attribute.

## Rules for lowering

- Clocks and resets are typed resources found from event controls and reset tests, and from
  a declared synchronous reset. Never from names.
- Width and signedness follow IEEE 1800-2017 §11.6 and §11.8, decided in elaboration. Every
  extension and truncation is an explicit node. Emission never chooses a width.
- Preserve reset kind, polarity and priority, and the memory read-during-write policy.
- Every variable has one driver. Multiple drivers, undriven reads, latches and loops are
  diagnostics.
- The flat plan is what `sim.rs` executes. If an import change alters behaviour, the corpus
  trace comparison (`v-parser/tests/corpus.rs`) fails.

## Diagnostics

- Every error has a stable FE code from the contract, a location in the original file, and a
  message. Tests match the code, not the text.
- No input may panic the tool. A construct the importer cannot handle yet is `FE100` with
  its name. It is never skipped.
- Report every error of a pass, sorted by (file, offset), independent of thread count.

## Testing and proof of done

- `./pre-ci.sh` must pass: `cargo fmt --check`, clippy with `-D warnings` across the
  workspace, tarpaulin, and tests with `RUSTFLAGS="-D warnings"`.
- `v-parser/tests/frontend.rs`: one rejection test per FE code, plus semantic tests.
- `v-parser/tests/corpus.rs`: R1–R5 import and verify, and with Verilator installed, the
  flat plan matches Verilator's trace of the original RTL on every output and cycle.
- Determinism: diagnostics are identical with 1 and N threads.
- Record per-pass timings (`--perf`) before and after any change that claims a speedup.

## Things not to do

- Do not create ops, types or attributes from inside a rayon task.
- Do not put `Rc`, `RefCell`, `Arc<Mutex<_>>`, pliron handles or `sv-parser` nodes inside
  the AST or the plan.
- Do not let a `HashMap` iteration order reach output or diagnostics.
- Do not decide anything in pass 7. Push it back into elaboration, where it can be tested
  without a `Context`.
- Do not widen the accepted subset without updating `docs/frontend_subset.md` in the same
  change.
