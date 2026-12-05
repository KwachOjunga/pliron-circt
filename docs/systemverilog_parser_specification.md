# `v-parser`: the Verilog/SystemVerilog front-end

> **Note.** This document describes how `v-parser` is built and where it
> stands. The accepted language and its meaning after import are defined by
> [frontend_subset.md](frontend_subset.md). Where they disagree, that document
> wins, and section 7 lists where `v-parser` is narrower.

## 1. Status

- `v-parser` is a member of the workspace. `pre-ci.sh` builds, lints and
  tests it.
- It imports the reference corpus R1–R5 into `hw` + `comb` + `seq`, and the
  emitted IR passes `verify_op` and `validate_module`.
- `v-parser/tests/corpus.rs` checks the import against Verilator. It replays
  each testbench's stimulus through the elaborated design and compares every
  output on every cycle of the trace (about 100 000 cycles over the five
  designs). All five match.
- `v-parser/tests/frontend.rs` has one rejection test per FE code in the
  contract, and semantic tests for precedence, widths, signedness, shifts,
  case matching, generate, hierarchy, memories and wide literals.

## 2. Use

```bash
cargo run -p v-parser -- --config designs/R4/config.toml designs/R4/rtl/*.sv
```

The options are the usual simulator ones (`-f`, `-y`, `-v`, `+incdir+`,
`+define+`, `--top`), plus:

- `--config <config.toml>` reads `top`, `clock`, `reset`, `reset_kind` and
  `reset_polarity`. They are claims the import checks (FE405, FE409, FE411).
  `reset_kind = "sync"` declares a synchronous reset.
- `--clock`, `--reset`, `--reset-kind`, `--reset-polarity` set the same
  claims on the command line.
- `--threads`, `--single-unit`, `--perf` (per-pass timings), `--stats`.

Diagnostics go to standard error in the contract's format. The IR goes to
standard output, or to `-o`.

From Rust:

```rust
use v_parser::{driver::compile_sources, link::DesignConfig};
let res = compile_sources(&mut ctx, &[("top.sv", text)], &DesignConfig::default());
// res.module: Option<ModuleOp>, res.diagnostics, res.flat (the elaborated plan)
```

`driver::elaborate_sources` runs everything up to emission without a
`Context`, and returns the flat plan that [`sim::Sim`](../v-parser/src/sim.rs)
executes.

## 3. Architecture

The pipeline is built like the mold linker. Most of the work is in a few flat
passes over independent items. Each pass is either data-parallel or a cheap
serial merge in a deterministic order.

| Pass | File | Work | Parallel over |
|---|---|---|---|
| 1 | `passes/pass1_cmdline.rs` | expand `-f` lists, assign file priorities | serial |
| 2 | `passes/pass2_load.rs` | read each file once, leak it to `'static` | serial |
| 3 | `passes/pass3_parse.rs`, `syntax.rs` | preprocess, parse, convert to the AST | files |
| 4 | `passes/pass4_resolve.rs` | one definition table, collisions decided by priority | serial |
| 5 | `passes/pass5_liveness.rs` | top selection, reachability, lazy `-y` loading, recursion | serial |
| 6 | `passes/pass6_elaborate.rs`, `elab.rs` | each (module, parameters) specialization into a plan | specializations, in waves |
| 6b | `link.rs` | signal kinds, design checks, flattening, loop check | serial |
| 7 | `passes/pass7_emit.rs` | the flat plan into IR | serial (one `Context`) |
| 8 | `passes/pass8_verify.rs` | dialect verifiers, diagnostic sort | serial |

The rules that shape it:

- **One writer.** A pliron `Context` is not `Sync`, so passes 1–6b never touch
  it. They produce plain data, and pass 7 translates it. Pass 7 makes no
  decisions, so every decision can be tested without a `Context`.
- **No parser types across threads.** `sv-parser`'s `SyntaxTree` is not
  `Sync`. Each parse task converts its tree into [`ast`](../v-parser/src/ast.rs)
  and drops it. Only `syntax.rs` imports `sv-parser`, so the parser can be
  replaced (issue 002) without touching the rest.
- **Specializations, not modules.** Pass 6 elaborates each distinct (module,
  parameter values) pair once. The top is wave 0. Each wave yields the
  children of the next wave. Results are merged in key-index order.
- **Determinism.** Diagnostics are sorted by (file, offset, code). Tables are
  keyed by priority and offset, never by thread timing. A test checks that
  one thread and four threads give the same output.
- **Stop early.** The pipeline stops after a pass that reports an error, so a
  later pass never reports a consequence of an earlier problem.

Elaboration's output is [`graph::Spec`](../v-parser/src/graph.rs): a dataflow
graph whose nodes are exactly the `comb` ops (with explicit widths), plus
variables with one driver each, registers with their reset contract,
memories with read and write ports, and instances. Creating a node folds it
when its operands are constant. That is how parameters, genvars and ranges
are evaluated: with the same code and the same width rules as hardware
expressions.

## 4. What the import produces

By default, `v-parser` emits one `hw.module` for the top, with the hierarchy
flattened into it. With `--keep-hierarchy` (`run_pass7_hierarchical`), it
emits one `hw.module` per (module, parameter values) specialization, children
before parents, with each instance as an `hw.instance`. Instance outputs drive
the parent's wires, resized explicitly where the widths differ. Module names
are the source names, with a parameter suffix (`add_W8`) when a module has
several specializations. Pass 8 then validates the whole set
(`validate_modules`), including each instance against its callee. Either way,
the contents are as follows:

- **Ports.** Data ports are `iN`. A port is `!seq.clock` if it reaches a
  `posedge` (directly or through instance ports). It is `!seq.reset` if it is
  an asynchronous reset or the declared synchronous reset. These kinds come
  from use, never from names.
- **Variables.** Every driven variable is one `hw.wire`, named with its
  instance and generate path (`u_rx.state`, `g_reg[3].x`, `regs[5]`). The body
  is a graph region, so the wire is created first and connected to its driver
  afterwards. That is how register feedback is built.
- **Logic.** One `comb` op per node: `add`, `sub`, `mul`, `divu`/`divs`,
  `modu`/`mods`, `and`, `or`, `xor`, `not`, `neg`, `shl`, `shru`, `shrs`,
  `icmp`, `mux`, `concat`, `extract`, `replicate`, `all`, `any`, `parity`,
  plus `hw.constant`. A constant chosen for a source `x` carries an
  `x_assumed` attribute.
- **Registers.** `seq.compreg` when there is no reset. Otherwise
  `seq.firreg`, with `is_async_reset` and `reset_polarity` taken from the
  process and a constant reset value.
- **Memories.** `seq.hlmem` with `read_during_write = "read-first"`,
  `seq.hlmem_write` with the path condition as enable, and `seq.hlmem_read`.
  A read with an enable (R3's `if (do_pop) rdata <= mem[rd_ptr]`) uses option
  1 of decision D3: the read port, plus registers `rdata$rd_sel` and
  `rdata$rd_hold`.
- **Arrays written only at constant indices** become one variable per element,
  and a dynamic read becomes a mux chain (R5's register file).

## 5. Semantics in `elab.rs`

| Rule (`frontend_subset.md`) | Where |
|---|---|
| IEEE 1800 §11.6 / §11.8 sizing and signedness | `Elab::ty` (self-determined), `Elab::lower` (context propagation), `Elab::lower_assign` |
| 4-state policy (FE201–FE205) | literal lowering with the `Use::Value` / `Use::Operand` context, `case_label` |
| Combinational processes, latches (FE304, FE305) | `always`, `stmt`, `merge`: symbolic execution with per-bit assignment masks |
| Sequential processes, temporaries (FE307) | `ff`: nonblocking targets read the pre-edge value; blocking temporaries read the process value |
| Resets (FE403–FE412) | `ff`, `reset_test`: reset extracted from the outermost `if` |
| Case (first match, `casez` / `casex` masks) | `case`, `case_label` |
| Memories and arrays (FE501–FE505) | `classify_arrays`, `write`, `assign_stmt` |
| Parameters and generate (FE601, FE602) | `header`, `param`, `collect`, `gen_for` |
| Hierarchy (FE604–FE606) | `instance`, `header_ports` |

`link.rs` holds the rules that need every specialization: clock and reset
kinds through ports, FE302, FE401, FE402, FE404, FE405, FE408, FE409, FE411,
flattening, and FE303.

## 6. `sv-parser` workarounds

`syntax.rs` corrects these behaviours of `sv-parser` 0.13.5:

- **No operator precedence.** `a + b * c` can come back as `(a + b) * c`. Each
  unparenthesized operator chain, including `?:`, is flattened back into
  tokens and re-parsed with the precedence of IEEE 1800 table 11-2.
- **A bare name can parse as a call with no arguments** (`WIDTH` in a range).
  It is read as an identifier.
- **`T x;` with a typedef `T` can parse as a net of a user nettype.** It is
  read as a variable of type `T`.
- **Plain names carry an empty class-qualifier node.** An empty qualifier is
  ignored.
- **A parameter value such as `#(.W(XLEN))` can parse as a type.** A bare type
  name is read back as an identifier.

## 7. Narrower than the contract

[v-parser/README.md](../v-parser/README.md) lists every current limitation of
the binary, from the user's side. This section covers the ones that make it
narrower than the contract.

| Gap | Effect |
|---|---|
| D1 is open | A declared synchronous reset whose process keeps some registers unreset is FE412. This is the case for R3 and R5 when their `config.toml` is used. Without the declaration they import with the reset as ordinary logic, which has the same behaviour. |
| D2 is open | Combinational memory reads are FE503. |
| D3 is open | Implemented with option 1 (section 4). |
| Continuous partial assignment | `assign y[3:0] = ...` is FE100. |
| Level-sensitive event lists | Every `always @(a or b)` is FE104, complete or not. |
| Declared synchronous reset | Applies to the top module's processes only. |
| Memories | One write per process (FE504). A read must be the whole right-hand side of a `<=` (FE503). |
| Indexed part-select | Dynamic `v[i +: w]` only on descending vectors. |
| `` `include `` locations | A diagnostic inside an included file points at the preprocessed line, not at the included file. |

## 8. Not done yet

- **Gate G1** (issue 007) runs the comparison on the emitted IR. The corpus
  test runs it on the flat plan, which pass 7 translates one to one.
- **Performance** has not been measured on a large corpus. `--perf` reports
  per-pass times. `sv-parser` is expected to be the ceiling, and issue 002
  weighs it against slang.
- **Hierarchy.** It is flattened by default, and `--keep-hierarchy` keeps
  it. The checks that need the whole design (FE303 across modules, FE404) and
  the corpus simulation still run on the flattened design. Parallel and
  incremental emission per module is issue 047.
