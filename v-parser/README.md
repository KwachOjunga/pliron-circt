# v-parser

`v-parser` imports synthesizable Verilog/SystemVerilog into the `hw`, `comb`
and `seq` dialects of `pliron-circt`.

- [docs/frontend_subset.md](../docs/frontend_subset.md) defines what it
  accepts and what each construct means.
- [docs/systemverilog_parser_specification.md](../docs/systemverilog_parser_specification.md)
  describes how it is built.

This file covers how to run the binary and what it cannot do yet.

## Running it

```bash
cargo run -p v-parser -- [options] <files...>
```

| Option | Meaning |
|---|---|
| `-f <list>` | File list (files, `+incdir+`, `+define+`, `-y`, `-v`, nested `-f`) |
| `-y <dir>` | Search `<dir>` for undefined modules (`<name>.sv`, then `<name>.v`) |
| `-v <file>` | Library file |
| `-I <dir>`, `+incdir+<dir>` | Include path |
| `-D K=V`, `+define+K=V` | Macro |
| `--top <name>` | Top module |
| `--config <config.toml>` | `top`, `clock`, `reset`, `reset_kind`, `reset_polarity` |
| `--clock`, `--reset`, `--reset-kind`, `--reset-polarity` | The same, on the command line |
| `--single-unit` | Parse every file as one compilation unit, so macros carry over |
| `--threads <n>` | Worker threads (default: cores, up to 32) |
| `--perf`, `--stats` | Per-pass timings, pipeline counts |
| `-o <file>` | Write the IR to a file instead of standard output |

Diagnostics go to standard error, each with an FE code and `file:line:column`.
The exit status is non-zero if there is any error.

## Examples

The examples are in [examples/](examples/). Run them from the repository root.
`v-parser/tests/examples.rs` runs each one and checks what it does, so they
stay correct.

### One file: [counter](examples/counter/counter.sv)

A parameterized counter with a synchronous reset. Declaring the reset makes
`count` a `seq.firreg` with a synchronous, active-high reset:

```bash
cargo run -p v-parser -- --reset rst --reset-kind sync v-parser/examples/counter/counter.sv
```

Without `--reset rst --reset-kind sync`, it still imports. The reset is then
ordinary logic: a `seq.compreg` with a mux in front, which behaves the same.

### A project: [project](examples/project/)

`top` instantiates `accumulator` (listed in [files.f](examples/project/files.f)),
which instantiates `sat_add`. `sat_add` is not listed: it is found in the
library directory given with `-y` and loaded only because it is used.

```bash
cargo run -p v-parser -- -f v-parser/examples/project/files.f -y v-parser/examples/project/lib --stats
```

```text
files loaded    : 2
definitions     : 2
live modules    : 3
specializations : 3
...
```

The output is one flattened `hw.module @top`. Variables are named by
instance path, for example `u_acc.u_add.wide`. `rst_n` is a `!seq.reset` and
`clk` is a `!seq.clock`, inferred from how they are used. Leave out `-y` and
the missing module is reported at the instance:

```text
error[FE604]: module 'sat_add' is not defined
  --> v-parser/examples/project/rtl/accum.sv:15:20
```

### Rejected code: [errors](examples/errors/)

```bash
cargo run -p v-parser -- v-parser/examples/errors/rejected.sv
```

```text
error[FE304]: inferred latch: 'y' is not assigned on every path through the process
  --> v-parser/examples/errors/rejected.sv:17:3
error[FE403]: falling-edge clock 'clk' is not supported in v1
  --> v-parser/examples/errors/rejected.sv:19:23
```

Every error of a pass is reported together. The pipeline stops at the first
pass with errors, though. In
[parse_stage.sv](examples/errors/parse_stage.sv), `===` and `#1` are
rejected while parsing (FE204, FE106), so its latch (FE304) is only reported
once those are fixed.

### The reference designs

The corpus in [designs/](../designs/) is the larger set of examples:

```bash
cargo run -p v-parser -- --config designs/R4/config.toml designs/R4/rtl/*.sv
```

## Limitations

### Input and output

- **One output module.** The binary prints the top module only, with the
  hierarchy flattened into it. It does not emit one `hw.module` per source
  module (issue 047).
- **The whole design at once.** Instantiated modules must be among the input
  files or findable with `-y`. Otherwise the result is FE604. A single file of
  a hierarchy cannot be imported on its own.
- **Output format.** The output is pliron's generic text form of the IR. No
  other format is produced: not SystemVerilog, a netlist, or AIGER.
- **No VHDL.** Only Verilog/SystemVerilog is read.
- **No partial output.** On any error, the IR is not printed. The pipeline
  stops after the first pass that reports errors, so a fix can uncover errors
  from later passes.
- **Locations in included files.** An error inside an `` `include ``d file
  points at the line of the preprocessed text, not at the included file.
- **The design config is a small TOML subset.** `--config` reads flat
  `key = "value"` lines and ignores any other key.
- **Library files.** A file given with `-v` is parsed in full. Laziness
  applies only to `-y` directories.

### Language

The subset is intentionally limited. These constructs are rejected with an
error (see the FE codes in
[docs/frontend_subset.md](../docs/frontend_subset.md#rejected-constructs)):

- `function` and `task`, `package` and `import`, `interface`
- `struct`, `union`, multi-dimensional packed or unpacked arrays
- procedural `for`, `while` and `repeat` loops (generate loops are fine)
- non-ANSI module headers (Verilog-1995 style port lists)
- `inout` ports, tri-state (`'z`), `wor` / `wand` / `tri` nets, multiple
  drivers
- latches, `always_latch`, and every level-sensitive `always @(a or b)`
  (write `always_comb` or `always @*`)
- more than one clock, clocks on the falling edge, gated or derived clocks
- `initial` and `final` blocks, `$readmemh`, delays, system tasks other than
  `$signed`, `$unsigned`, `$clog2` and `$bits`
- assertions, `===` / `!==`, `inside`, `++`, `+=`, streaming operators
- types other than `logic`, `reg`, `wire`, `bit`, `int`, `integer` and enums
  (for example `byte`, `longint`, `real`)

Narrower than the contract in v1:

- A continuous assignment must drive a whole variable or array element:
  `assign y[3:0] = ...` is rejected. Partial assignments inside processes are
  fine.
- A memory allows one write per process. A memory read must be the whole
  right-hand side of a `<=` in a clocked process, and its target must not be
  reset.
- A dynamic indexed part-select (`v[i +: 4]`) works only on descending
  vectors (`[msb:lsb]` with `msb >= lsb`).
- A declared synchronous reset (`reset_kind = "sync"`) is recognised only in
  the top module's processes. Elsewhere it is ordinary logic, with the same
  behaviour.

### Open design decisions

These are decisions D1–D3 in
[docs/frontend_subset.md](../docs/frontend_subset.md#open-decisions):

- **D1.** In a process with a reset, a register that is not reset keeps its
  value while reset is asserted. Representing that needs the reset as data,
  so it is rejected (FE412). R3 and R5 hit this when their declared
  synchronous reset is used. Without the declaration they import, with the
  reset as ordinary logic.
- **D2.** Combinational reads of a memory are rejected (FE503).
- **D3.** A memory read with an enable is built from a read port and two
  helper registers (`<name>$rd_sel`, `<name>$rd_hold`). This may change when
  D3 is decided.

### Verification and performance

- The import is checked against Verilator only on the reference designs
  R1–R5 (`v-parser/tests/corpus.rs`), through the simulator on the elaborated
  plan. Gate G1 (issue 007) will make the same comparison on the emitted IR.
- It has not been run on any design larger than R5, and its speed on large
  projects has not been measured. `sv-parser` is expected to be the
  bottleneck.
