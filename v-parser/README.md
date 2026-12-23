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
| `--format generic\|compact` | Print the IR in pliron's full syntax (default) or one short line per op |
| `--keep-hierarchy` | Emit one `hw.module` per module, connected by `hw.instance`, instead of flattening into the top |

Diagnostics go to standard error, each with an FE code and `file:line:column`.
The exit status is non-zero if there is any error.

## Reading the output

By default the IR is printed in pliron's generic syntax. That spells out
every op's full type signature and attributes, so it is long:

```text
v9 = comb.add (v4, v8) [] []: <(builtin.integer i4, builtin.integer i4) -> (builtin.integer i4)>;
```

`--format compact` prints the same IR one short line per op:

```bash
cargo run -p v-parser -- --format compact --reset rst --reset-kind sync v-parser/examples/counter/counter.sv
```

```text
module counter(in clk: clock, in rst: reset, in en: i1, out count: i4, out wrap: i1)
  count: i4 = reg(clk, next = %1, reset = rst sync active_high -> 4'd0)
  wrap: i1 = and en, %2
  %0: i4 = add count, 4'd1
  %1: i4 = mux en ? %0 : count
  %2: i1 = icmp eq count, 4'd15
  out count, wrap
```

- Every named variable keeps its source name, with its instance path when
  it comes from a submodule (`u_acc.total`). Other values are `%0`, `%1`, ….
- A variable's driver is printed on the variable's line. Constants are
  written inline as sized literals, and a value chosen for a source `x` is
  marked `/*x*/`.
- `reg(clk, next = …)` is `seq.compreg`. `reg(…, reset = r sync|async
  polarity -> value)` is `seq.firreg`. A memory prints as its read-during-write and
  write-conflict policies, `memory read-first last-wins`, with reads `m[addr] @clk` and writes `m[addr] <= data if enable @clk`.
- Registers and memories come first, then the logic, then the outputs.
- It is for reading only. Nothing parses it back, so use the default
  format when another tool reads the IR.

## Keeping the hierarchy

By default the whole design is flattened into one `hw.module` for the top,
with instance paths in the names (`u_rx.state`). With `--keep-hierarchy`,
each module is emitted as its own `hw.module` and each instance as an
`hw.instance`, as CIRCT's Verilog import does:

```bash
cargo run -p v-parser -- --keep-hierarchy --format compact --config designs/R4/config.toml designs/R4/rtl/*.sv
```

```text
module uart_tx(in clk: clock, in rst_n: reset, in start: i1, in data: i8, out tx: i1, out busy: i1)
  ...
module uart_rx(in clk: clock, in rst_n: reset, in rx: i1, out valid: i1, out data: i8, out frame_error: i1)
  ...
module uart(in clk: clock, in rst_n: reset, in tx_start: i1, ...)
  tx_busy: i1 = u_tx.busy
  rx_valid: i1 = u_rx.valid
  ...
  u_tx: uart_tx(clk = clk, rst_n = rst_n, start = tx_start, data = tx_data)
  u_rx: uart_rx(clk = clk, rst_n = rst_n, rx = rx)
  out tx, tx_busy, rx_valid, rx_data, rx_frame_error
```

- Modules are printed children first, and the top comes last.
- A module is emitted once for each distinct set of parameter values. A
  module used with a single parameter set keeps its source name. When there
  are several, each name gets a suffix from the values: `add` and `add_W8`.
  Instances with the same values share one module.
- A port is a clock or a reset in every module that passes it on, so `clk`
  and `rst_n` keep their types down the hierarchy.
- When an output port is narrower or wider than the variable it drives, the
  parent resizes it explicitly, just as an assignment would.
- `hw.instance` connections are checked against the callee's signature
  (`validate_modules`).

The checks that need the whole design (combinational loops across modules,
single clock) still run on the flattened design, so both modes reject the
same designs.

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

- **Flattened by default.** Without `--keep-hierarchy`, the output is one
  `hw.module` for the top. With it, the output has one module per module
  specialization. Either way, only modules the top reaches are emitted.
- **The whole design at once.** Instantiated modules must be among the input
  files or findable with `-y`. Otherwise the result is FE604. A single file of
  a hierarchy cannot be imported on its own.
- **Output format.** The output is the IR, in pliron's generic syntax or in
  the read-only compact form (`--format compact`). No other format is
  produced: not SystemVerilog, a netlist, or AIGER.
- **Memories are unnamed in the compact form.** `seq.hlmem` has no name
  attribute, so a memory prints as `%n`. Its reads and writes show where it
  is used.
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
  R1–R5: on the elaborated plan (`v-parser/tests/corpus.rs`), and on the
  emitted IR by gate G1 ([tools/irsim](../tools/irsim/README.md)).
- It has not been run on any design larger than R5, and its speed on large
  projects has not been measured. `sv-parser` is expected to be the
  bottleneck.
