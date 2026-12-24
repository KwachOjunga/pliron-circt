# Supported Verilog/SystemVerilog frontend subset (v1)

This document is the **contract** for the frontend that imports Verilog and
SystemVerilog into `hw` / `comb` / `seq`. It says which constructs the import
accepts and what each one means after import. It also lists every construct
the import rejects, with the reason, an example and the expected error.

Every frontend issue (002–008) implements part of this contract. An
importer that accepts a construct that is not listed here, or gives a
construct a different meaning, is wrong, even if the result looks plausible.

Status: **draft for review**. Implemented by `v-parser` on branch `bin-parser`. Open decisions are listed in
[Open decisions](#open-decisions). They must be settled before the issue that
needs them starts.

## Contents

- [Overview](#overview)
- [Goals and non-goals](#goals-and-non-goals)
- [Abstraction level and semantic model](#abstraction-level-and-semantic-model)
- [Input, compilation units and the top module](#input-compilation-units-and-the-top-module)
- [Diagnostics](#diagnostics)
- [Accepted constructs](#accepted-constructs)
- [Semantic rules](#semantic-rules)
- [4-state policy](#4-state-policy)
- [Rejected constructs](#rejected-constructs)
- [Corpus coverage](#corpus-coverage)
- [Relationship to the parser work](#relationship-to-the-parser-work)
- [Open decisions](#open-decisions)
- [Known limitations and future work](#known-limitations-and-future-work)

## Overview

```text
Verilog/SV source
   │  preprocess, parse                       (issue 002)
   ▼
syntax tree
   │  elaborate: parameters, generate, flatten (issue 003)
   ▼
flat modules with constant widths
   │  4-state policy                          (issue 004)
   │  process lowering                        (issue 005)
   │  memory import                           (issue 006)
   ▼
hw.module + comb + seq                        checked against source by gate G1 (tools/irsim)
```

The import is for **synthesizable RTL**. It reads a design as a synchronous,
single-clock, 2-state transition system. A construct is accepted only if it
has one meaning in that model that both simulation (Verilator, in 2-state
mode) and synthesis agree on. Every other construct is rejected with an error.
The import never drops a construct without an error.

## Goals and non-goals

### Goals

1. Import the reference corpus R1–R5 (`designs/`) without changing it.
2. Give every accepted construct one precise meaning in `hw` / `comb` /
   `seq`, so that gate G1 can compare the imported IR with Verilator cycle by
   cycle.
3. Reject everything else with an error that has a location, a stable code
   and a reason.
4. Keep the information that later stages need: reset kind, reset polarity
   and reset priority, memory conflict policies, instance paths, and widths.

### Non-goals (v1)

- Full IEEE 1800-2017 support. Simulation-only and verification-only
  constructs are out of scope.
- 4-state simulation semantics. The import is 2-state by design (see
  [4-state policy](#4-state-policy)).
- Latches, tri-state buses, `inout`, multiple drivers and resolved nets.
- More than one clock, clocks on the falling edge, gated or derived clocks.
- Hierarchy is flattened by default (issue 003). `v-parser
  --keep-hierarchy` keeps it: one `hw.module` per module specialization,
  connected by `hw.instance`. The meaning is the same either way.
- Matching any synthesis tool's behaviour where it differs from the
  standard's simulation semantics. Examples are `full_case` and
  `parallel_case` pragmas, and synthesis tools ignoring incomplete
  sensitivity lists.

## Abstraction level and semantic model

> An imported module means *a synchronous transition system over 2-state bit
> vectors, clocked by one rising-edge clock*, at the register-transfer level.

```text
S(t+1) = F(S(t), I(t))     F: the always_ff next-state logic
O(t)   = G(S(t), I(t))     G: continuous assignments and always_comb
```

- `S` is the set of variables assigned in `always_ff` processes, plus memory
  contents. `I` is the set of data input ports. `O` is the set of output
  ports.
- `F` and `G` are pure functions. They become `comb` ops. State becomes
  `seq.compreg`, `seq.firreg` and `seq.hlmem`.
- The clock is a `!seq.clock` resource that decides *when* `S` advances. It
  is not a Boolean input to `F` or `G`.
- An asynchronous reset is a `!seq.reset` resource that forces part of `S` to
  constants independently of the clock.

It does **not** mean:

- an event-driven simulation with delta cycles. The import does not model
  the order in which processes wake up. A design whose result depends on that
  order (a race) is rejected, not resolved;
- a netlist. Names, process boundaries and the order of statements are not
  hardware identity. Only ports, registers, memories and (until flattening)
  instances are;
- a timed model. `#` delays have no meaning in v1 and are rejected.

## Input, compilation units and the top module

- **Files.** Each source file is its own compilation unit, as IEEE 1800-2017
  §3.12.1 allows. `` `define `` state does not carry from one file to the
  next.
- **Preprocessor.** `` `define `` (with and without arguments), `` `undef ``,
  `` `ifdef `` / `` `ifndef `` / `` `elsif `` / `` `else `` / `` `endif ``,
  `` `include `` (resolved against `+incdir` paths) and `` `timescale `` are
  accepted. `` `timescale `` has no effect, because delays are rejected.
  `` `default_nettype `` is accepted only as `` `default_nettype none `` (see
  FE107).
- **Top module.** Given with `--top`, or from the design's `config.toml`.
  Without either, the top is the only module that nothing instantiates. If
  there is more than one, that is an error (FE603).
- **Design config.** The `clock`, `reset`, `reset_kind` and `reset_polarity`
  keys of `designs/R*/config.toml`, or the matching command-line options, are
  *claims* that the import checks. They are not hints. See
  [Clocks](#clocks) and [Resets](#resets). `clock_period_ns` has no meaning for the import.
  It is for the timing constraints, with at most three decimals.

## Diagnostics

Every error has this form:

```text
error[FE<nnn>]: <message>
  --> <file>:<line>:<column>
  = note: <reason or fix, optional>
```

- The **code** is stable. Tests match the code and the source location, not
  the message text, so the wording can improve without breaking tests.
- The import reports **every** error in a pass, not just the first. Errors
  are sorted by file, then by offset, so the output does not depend on thread
  count or map iteration order.
- No input may make the import panic. A construct the importer cannot handle
  yet gives `FE100` with the construct's name. It is never skipped.
- An error that names a variable, port or module uses the source name and,
  after flattening, the instance path (for example `u_rx.state`).

Code ranges:

| Range | Area | Implemented in |
|---|---|---|
| FE1xx | Constructs outside the subset | 002 (syntax), 003, 005 |
| FE2xx | 4-state policy | 004 |
| FE3xx | Drivers and processes | 005 |
| FE4xx | Clocks and resets | 005 |
| FE5xx | Memories and arrays | 006 |
| FE6xx | Elaboration and hierarchy | 003 |
| FE7xx | Widths and literals | 002, 003 |

Codes below FE100 belong to the tool rather than the language: FE001 for a
file that cannot be read, FE002 for a syntax error from the parser, and FE003
for emitted IR that fails a dialect verifier (an importer bug).

## Accepted constructs

Each row says what the construct becomes. "Section" points to the rule that
fixes its meaning.

### Design units and ports

| Construct | Meaning after import | Section |
|---|---|---|
| `module … endmodule` with an ANSI header | one `hw.module`, flattened into the top in v1 | [Hierarchy](#hierarchy) |
| `input` / `output` ports of a data type | module inputs and outputs of type `iN` | [Types](#types) |
| `input` port used as a clock | `!seq.clock` input | [Clocks](#clocks) |
| `input` port used as an asynchronous reset | `!seq.reset` input | [Resets](#resets) |
| `output logic` driven by a process | output driven by that process's value | [Drivers](#drivers) |
| module instance with named (`.p(e)`), implicit named (`.p`) or positional port connections | flattened by default, with the instance path kept in names; `hw.instance` with `--keep-hierarchy` | [Hierarchy](#hierarchy) |
| parameter overrides `#(.P(v))` or `#(v)` | elaborated to constants | [Parameters](#parameters) |

### Types and declarations

| Construct | Meaning after import | Section |
|---|---|---|
| `logic`, `reg`, `wire`, `bit` | `iN`, 2-state | [Types](#types), [4-state](#4-state-policy) |
| packed range `[msb:lsb]`, either direction, constant bounds | width `abs(msb - lsb) + 1`; bit numbering kept for selects | [Types](#types) |
| `signed` / `unsigned` qualifiers | signedness of the variable for expression typing; the IR type stays signless | [Widths and signedness](#widths-and-signedness) |
| `int`, `integer` | 32-bit signed value (`integer` is treated as 2-state) | [Types](#types) |
| `typedef` of a packed vector type | the vector type | [Types](#types) |
| `typedef enum <base> { … }` with an explicit packed base type | the base type; each label is a constant | [Types](#types) |
| one unpacked dimension `T m [D]` or `T m [lo:hi]` | a memory or an array of registers | [Memories and arrays](#memories-and-arrays) |
| `parameter`, `localparam` (typed or untyped) | constants after elaboration | [Parameters](#parameters) |
| net declaration assignment `wire [3:0] w = e;` | the same as `wire [3:0] w; assign w = e;` | [Drivers](#drivers) |

### Processes and statements

| Construct | Meaning after import | Section |
|---|---|---|
| `assign lhs = e;` | continuous driver of `lhs` | [Drivers](#drivers) |
| `always_comb`, `always @*`, `always @(*)` | combinational process: `comb` mux trees | [Combinational processes](#combinational-processes) |
| `always_ff @(posedge c)` and `always @(posedge c)` | sequential process: `seq.compreg` | [Sequential processes](#sequential-processes) |
| `always_ff @(posedge c or posedge r)` / `… or negedge r` (and the `always` form) | sequential process with an asynchronous reset: `seq.firreg` | [Resets](#resets) |
| `begin … end`, named blocks `begin : name` | sequencing; the name is a debug name only | |
| `if` / `else` | priority selection: nested `comb.mux` | [Combinational processes](#combinational-processes) |
| `case`, `casez`, `casex`, with `default` | first-match selection: a priority chain of `comb.mux` | [Case statements](#case-statements) |
| `unique`, `unique0`, `priority` qualifiers on `case` and `if` | accepted; no effect on meaning | [Case statements](#case-statements) |
| blocking `=` in a combinational process | sequential update of the process's local view | [Combinational processes](#combinational-processes) |
| nonblocking `<=` in a sequential process | next-state assignment | [Sequential processes](#sequential-processes) |
| blocking `=` in a sequential process, to a process-local temporary | an intermediate value, not state | [Sequential processes](#sequential-processes) |

### Generate and elaboration

| Construct | Meaning after import | Section |
|---|---|---|
| `for (genvar i = …; …; …) begin : name … end`, with or without `generate` / `endgenerate` | unrolled; each iteration is its own scope | [Parameters](#parameters) |
| `if` / `else` and `case` generate | the selected branch only | [Parameters](#parameters) |
| `genvar` used in an expression | a constant | [Parameters](#parameters) |

### Expressions

| Construct | Becomes | Notes |
|---|---|---|
| sized literals `8'hff`, `4'b1010`, `12'd7`, `'o17`, of any width | `hw.constant` | arbitrary width, never truncated to 64 bits |
| unsized literals `42` | 32-bit signed constant | IEEE 1800 §5.7.1 |
| fill literals `'0`, `'1` | constant of the context width | `'x` and `'z`: see FE201 |
| `+`, `-` (binary and unary), `*` | `comb.add`, `comb.sub`, `comb.neg`, `comb.mul` | modulo 2^N at the expression width |
| `/`, `%` | `comb.divu` / `divs`, `comb.modu` / `mods` | division by zero: see [4-state policy](#4-state-policy) |
| `**` with constant operands | constant | otherwise FE110 |
| `&`, `\|`, `^`, `~`, `~^`, `^~` | `comb.and`, `or`, `xor`, `not` | |
| reductions `&`, `\|`, `^`, `~&`, `~\|`, `~^` | `comb.all`, `comb.any`, `comb.parity` (plus `comb.not`) | result is 1 bit |
| `!`, `&&`, `\|\|` | reduce to 1 bit, then `comb.and` / `or` / `not` | |
| `==`, `!=`, `<`, `<=`, `>`, `>=` | `comb.icmp` with the predicate chosen by signedness | |
| `<<`, `<<<`, `>>`, `>>>` | `comb.shl`, `comb.shru`, `comb.shrs` | `>>>` is arithmetic only for a signed operand |
| `c ? a : b` | `comb.mux` | `c` is reduced to 1 bit |
| `{a, b}`, `{n{a}}` | `comb.concat`, `comb.replicate` | `n` must be a positive constant |
| bit-select `v[i]`, constant or dynamic | `comb.extract`, or a shift and extract | out of range: see [Selects](#selects-and-indices) |
| part-select `v[h:l]` with constant bounds | `comb.extract` | |
| indexed part-select `v[b +: w]`, `v[b -: w]`, constant `w` | shift and extract | |
| array element `m[i]` | memory read, register select or mux tree | [Memories and arrays](#memories-and-arrays) |
| `$signed(e)`, `$unsigned(e)` | no bits change; the signedness for typing changes | |
| `$clog2(e)`, `$bits(T or e)` with constant arguments | constants | elaboration only |
| size cast `N'(e)`, signedness cast `signed'(e)` / `unsigned'(e)` | extension or truncation, made explicit | [Widths and signedness](#widths-and-signedness) |
| enum label, `parameter`, `localparam`, `genvar` | constants | |

## Semantic rules

### Types

- All accepted data types become signless `iN` with `N ≥ 1`. Signedness is a
  property of *expressions* (IEEE 1800 §11.8), and it chooses the `comb`
  operation (`divs` against `divu`, `slt` against `ult`, `shrs` against
  `shru`). It is not part of the IR type.
- `logic`, `reg` and `wire` are 4-state in the standard and 2-state after
  import (see [4-state policy](#4-state-policy)).
- An enum becomes its base type. Labels without explicit values are numbered
  0, 1, 2, … as in IEEE 1800 §6.19. An enum without an explicit base type is
  `int` (32 bits). Assigning a value that is not a label is legal in the
  standard. The import does not check it, and the value is kept.
- `wire` and variable kinds do not change meaning. Both are values driven
  according to [Drivers](#drivers).

### Widths and signedness

The import implements the expression sizing rules of IEEE 1800-2017 §11.6 and
the signedness rules of §11.8 exactly. After import, every width change is an
explicit op:

- **Extension.** A context-determined operand narrower than its context is
  extended *before* the operation: with zeros if the expression is unsigned,
  and with copies of the sign bit (`comb.replicate` and `comb.concat`) if it
  is signed. An expression is signed only if every operand in it is signed.
- **Truncation.** Assigning a wider value to a narrower variable keeps the
  low bits (`comb.extract`). This is legal and is not an error.
- **Self-determined operands** keep their own width. These are shift amounts,
  index and select expressions, concatenation and replication operands, and
  the operands of reductions and logical operators. For example, in R4 the
  index `bit_idx + 3'd1` is a 3-bit sum, so `7 + 1` is `0`.
- **Shifts.** The amount is unsigned. A shift by at least the operand width
  gives 0 for `<<`, `>>` and an unsigned `>>>`, and all sign bits for a
  signed `>>>`. When the IR needs the amount at the operand's width, the
  import must not truncate it. An amount that does not fit the operand width
  becomes "shift by everything" (saturated), because truncation would change
  the result.
- **Comparisons** extend both operands to the wider of the two, using the
  rule above, and give 1 bit.

### Selects and indices

- A constant bit-select or part-select outside the declared range is an
  error (FE701).
- A dynamic bit-select read outside the range gives `x` in the standard. The
  import treats it as a don't-care and gives 0 with `x_assumed` (see
  [4-state policy](#4-state-policy)).
- A dynamic bit-select write outside the range has no effect, as the
  standard says.
- Bit numbering follows the declaration. `v[0]` of `logic [0:7] v` is the
  most significant bit.

### Parameters

- A parameter's value is a constant expression over literals, other
  parameters, `genvar`s and the constant functions `$clog2` and `$bits`. It is
  evaluated with the sizing rules above, at the parameter's declared type
  (`int` if it has none and the value fits in 32 bits).
- After elaboration no symbolic parameter is left (issue 003). A parameter
  that cannot be evaluated is an error (FE601).
- A generate loop must terminate within a fixed bound (FE602). Each iteration
  is a separate scope, named `name[i]` after the block name.

### Hierarchy

- Every instantiated module must be defined in the input (FE604). A module
  that instantiates itself, directly or indirectly, is an error (FE605).
- By default, hierarchy is flattened. Each op created from an instance keeps
  its instance path (for example `uart.u_rx`) in its name. Port connections
  become direct connections. With `--keep-hierarchy`, each distinct (module,
  parameter values) pair is one `hw.module`, and each instance an
  `hw.instance`. An expression in a port connection is evaluated
  in the parent and sized to the port width as an assignment would be.
- A port left unconnected is an error for inputs (FE606) and allowed for
  outputs.

### Drivers

After elaboration, each **variable** has exactly one driving construct: one
continuous assignment, one combinational process or one sequential process.
"Variable" means a whole packed variable, or one element of an unpacked
array when every index that writes it is constant (see
[Memories and arrays](#memories-and-arrays)).

- Two driving constructs for the same variable are an error (FE301), even if
  they write different bits. Bit-level multiple drivers are a v1 limitation.
- An output port or variable that is read but never driven is an error
  (FE302). See [4-state policy](#4-state-policy).
- A combinational loop, through any number of processes and assignments, is
  an error. The import reports it as FE303 with the variables on the cycle.
  The check is the `hw.module` cycle verifier (`src/hw/cycles.rs`), mapped
  back to source names.

R5 shows the per-element rule: `assign regs[0] = '0;` drives element 0, and
the generate loop drives elements 1–31, each in its own process. This is
legal.

### Combinational processes

An `always_comb` or `always @*` process means a pure function. The import
gives it the standard's sequential meaning within the process: statements
run in order, and a blocking assignment updates the value that later
statements read.

- Every variable the process assigns must be assigned on **every** path
  through it. Otherwise the variable would keep its old value, which is a
  latch. This is error FE304, which names the variable and one path that does
  not assign it. A default assignment at the top of the process, or a
  `default` arm, makes the assignment complete.
- A variable the process assigns must not be read before it is assigned on
  some path (FE305). That read would see the previous value, which is also a
  latch.
- A nonblocking assignment in a combinational process is an error (FE306).

The result is a `comb.mux` tree per assigned variable, with `if` conditions
and case matches as selectors.

### Case statements

- `case` compares the case expression with each item using `==` in 2-state
  semantics. The **first** item that matches is taken, as in the standard.
  Overlapping items are legal and resolved by order.
- `casez` treats `z` and `?` bits in the *items* as wildcards. `casex` also
  treats `x` bits in the items as wildcards. Each such item becomes
  `(expr & mask) == (value & mask)`. Because values are 2-state, the case
  expression never contains `x` or `z`, so the two forms differ only in which
  item characters are wildcards.
- `unique`, `unique0` and `priority` are **accepted and ignored**. They are
  run-time assertions in the standard. Synthesis tools use them to remove
  priority logic or the hold behaviour, which can change the meaning when
  the assertion fails. The import never relies on them. A `unique case`
  without `default` that does not cover every value in a combinational
  process is still an incomplete assignment (FE304).
- A plain `case` item that contains `x` or `z` is an error (FE203). In the
  standard it never matches a 2-state value, so it is almost always a
  `casez` that was meant, and the "`x` becomes 0" rule would silently change
  it into a match.

### Sequential processes

A sequential process is `always_ff` (or `always`) with an event control of
exactly one clock edge, optionally followed by one reset edge.

- **Nonblocking assignments** (`<=`) assign the next state. A variable that
  is not assigned on some path keeps its value, which becomes a feedback mux,
  not an error. The **last** nonblocking assignment to a variable on a path
  wins, as in the standard.
- **Reads** inside the process see the state before the edge, whatever
  their position relative to nonblocking assignments.
- **Blocking assignments** (`=`) are allowed only for a variable that is
  declared in the process's block, or that is read only in that process,
  *and* that is assigned before it is read on every path (FE307). Such a
  variable is an intermediate value, not state. Any other blocking
  assignment in a sequential process can race with other processes, and is
  rejected.
- A variable assigned with a nonblocking assignment in a sequential process
  becomes one register. The import uses:
  - `seq.firreg` (`is_async_reset = true`) for a variable assigned in the
    reset branch of a process with an asynchronous reset;
  - `seq.firreg` (`is_async_reset = false`) for a variable assigned in the
    reset branch of a declared synchronous reset (see [Resets](#resets));
  - `seq.compreg` otherwise, with the hold and enable logic as `comb.mux`
    feedback.

### Clocks

- A signal used as `posedge c` in a sequential process is a clock. It must be
  an `input` port of the top module, or connected to one through instance
  ports (FE401). The import types it `!seq.clock`.
- A clock must not be used as data anywhere: not in an expression, a
  condition or an assignment (FE402). This follows the type-class rules in
  [type_classes.md](type_classes.md).
- `negedge` on a clock is an error in v1 (FE403). `seq.compreg` and
  `seq.firreg` have no edge attribute, so a falling edge cannot be
  represented.
- More than one clock in the elaborated design is an error in v1 (FE404). The
  core dialects do not yet give clocks a domain identity (audit M4), and SDC
  generation (issue 025) assumes one clock.
- If the design config names a clock, it must be the clock found here
  (FE405).

### Resets

A register's reset contract is part of its meaning: kind (synchronous or
asynchronous), polarity, value and priority. The import extracts it from the
process, and never guesses it from a name.

**Asynchronous reset.** The process has two edges, `@(posedge c or posedge r)`
or `@(posedge c or negedge r)`, and its body must have this shape:

```systemverilog
always_ff @(posedge clk or negedge rst_n)
  if (!rst_n) <reset branch>      // the reset test
  else        <clocked branch>
```

- The reset test must be `r`, `!r`, `~r`, `r == 0` or `r == 1` (any
  width-1 constant). Its polarity must match the edge: `posedge` with an
  active-high test, `negedge` with an active-low test (FE406).
- The reset branch may contain only nonblocking assignments of **constant**
  values (FE407). `seq.firreg` requires constant asynchronous reset values,
  and anything else would read state while the clock is not running.
- The reset signal must not be used anywhere else as data (FE408). It becomes
  `!seq.reset`, and the IR has no way to read a reset as data (see decision
  D1).
- A variable assigned in the clocked branch but not in the reset branch is
  not reset. While reset is asserted it **keeps its value**, because the
  clocked branch does not run. See decision D1 for how this is represented.

**Synchronous reset.** A synchronous reset is, by the standard, an ordinary
`if` at the top of a one-edge process. The import makes it a reset only when
the design config or the command line declares it
(`reset_kind = "sync"`, `reset = "<port>"`, `reset_polarity`). Then:

- the declared port must be a top-level input (FE409);
- every sequential process that uses it must have the shape above, with the
  reset test as the outermost `if`. Any other read of the port in a
  sequential process of the top module is an error (FE410). A reset that
  reaches a process under another name, through an `assign` or a port of a
  submodule, is not recognized and stays ordinary logic. Variables assigned in the reset
  branch become `seq.firreg` with `is_async_reset = false` and the declared
  polarity;
- reset values must be constants (FE407);
- the other rules for asynchronous resets apply in the same way.

Without a declaration, an `if (rst)` in a one-edge process is ordinary logic:
`seq.compreg` with a feedback mux. That is the same behaviour, but the reset
is no longer visible to register mapping (issue 020). The import issues no
error for this.

**Priority.** In both kinds reset has priority over everything in the
clocked branch, including enables, because the clocked branch is the `else`
of the reset test. This is the `seq.firreg` contract
([seq_dialect.md](seq_dialect.md)).

**Config check.** If the design config gives `reset_kind = "async"`, the
reset found in the event controls must be that port with that polarity
(FE411).

### Memories and arrays

An unpacked array `T m [D]` is imported in one of two ways, decided after
elaboration:

1. **Array of registers.** Every write to `m` uses a constant index (after
   generate unrolling). Each element is then a separate variable under
   [Drivers](#drivers), and becomes its own register or value. A dynamic read
   `m[i]` becomes a `comb.mux` tree over the elements. R5's register file is
   this case.
2. **Memory.** Some write to `m` uses a dynamic index. Then `m` becomes one
   `seq.hlmem` of depth `D` and element type `T`, and:
   - every write is a nonblocking assignment in **one** sequential process
     on the design clock (FE501). Writes from two processes are multiple
     drivers (audit C10);
   - the memory is not reset. An assignment to `m` in a reset branch is an
     error (FE502);
   - each read `m[i]` is inside a sequential process on the same clock, and
     its result is assigned directly to a register. This is a synchronous
     read port, `seq.hlmem_read` (FE503). Combinational reads of a memory
     are decision D2;
   - each write becomes `seq.hlmem_write`. The enable is the condition of the
     path to the write.

**Conflict policies** (issue 006) come from nonblocking semantics, not from
pragmas:

- `read_during_write`: every read sees the contents before the edge, because
  nonblocking writes commit after all reads. A memory imported under these
  rules is therefore always `read-first`.
- `write_conflict`: when two writes in the same process can hit the same
  address in one cycle, the last write in program order wins (`last-wins`).
  The import never chooses `undefined`.

**Addresses.** A write outside `[0, D)` has no effect. A read outside it is a
don't-care and gives 0, with `x_assumed`. The `seq` address-width rules
(issue `seq-contract`) apply to the IR that results.

**Initial contents.** There are none. Memory contents and unreset registers
are undefined until written. `$readmemh` and `initial` blocks are rejected
(FE120).

## 4-state policy

Verilog `logic` is 4-state (`0`, `1`, `x`, `z`). `hw`, `comb`, `seq` and
`synth` are 2-state. The import converts at this boundary, by the rules
below, and every optimization after it may assume 2-state semantics
([synth_dialect.md](synth_dialect.md), "Relationship to 4-state logic").
Issue 004 implements these rules, with one test per rule.

| Source | Import | Why |
|---|---|---|
| `x` or `z` bits in a constant that is **assigned** (a right-hand side, a mux arm, a reset value) | don't-care: the bits become 0, and the op is marked `x_assumed` | An assigned `x` tells synthesis "any value". 0 is one of them. The attribute keeps the source intent for debugging and for G1 (see below). |
| `x` or `z` bits in a constant used anywhere else (a comparison, a condition, an index, a shift amount, an arithmetic operand) | error FE202 | `a == 4'bx` is never true in the standard. Making it `a == 0` would change the design. |
| `'x`, `'z` fill literals | as the two rows above | |
| `x` or `z` in a plain `case` item | error FE203 | see [Case statements](#case-statements) |
| `z`, `?` in `casez` items; `x`, `z`, `?` in `casex` items | wildcard bits, expanded to masks | no `x` propagates |
| `===`, `!==` | error FE204 | they compare `x` and `z` as values, which 2-state cannot express |
| `==?`, `!=?` | error FE100 (v1) | wildcard equality; may be added later using the `casez` masks |
| a read of a variable or net with no driver | error FE302 | in the standard it reads `z` or `x`; there is no implicit `x` |
| driving `z` (`assign y = en ? a : 'z;`) | error FE205 | tri-state |
| a dynamic select or memory read out of range | don't-care, 0 with `x_assumed` | the standard gives `x` |
| division or remainder by zero | don't-care | the standard gives `x`; `synth` refines it to all-ones (issue 011) |
| an unreset register or memory before its first write | undefined | the standard starts at `x` |

**What G1 compares.** Gate G1 runs Verilator in 2-state mode on the source.
Verilator then gives a value where the standard gives `x`, and that value can
differ from the import's choice. So G1 must not compare a value that came
from a don't-care: an `x_assumed` constant, an out-of-range read, a division
by zero, or state before its first write or reset. The testbenches already
avoid most of these. R2's result register is compared only after the first
edge, for example. `tools/irsim` tracks these values bit by bit and leaves
them out of the comparison ([its README](../tools/irsim/README.md)).

**Optimizations.** An optimization that is correct under 2-state semantics,
such as `and(a, 0) → 0`, can be wrong under 4-state simulation. It is legal
after import because the import has removed every `x` and `z`. Gate-level
simulation must therefore be compared with RTL in 2-state mode (issue 030).

## Rejected constructs

Every row has an example and the expected error. The tests for each code
live with the issue in the "Implemented in" column of
[Diagnostics](#diagnostics). Each test uses the example shown here, or a
smaller one.

### FE1xx: constructs outside the subset

`FE100` is the general code for a construct the importer does not support.
The message names it:

```text
error[FE100]: unsupported SystemVerilog construct: <name>
```

The codes below are for constructs with their own reason. They are listed so
that their tests and reasons are fixed.

| Code | Construct | Example | Expected message | Reason |
|---|---|---|---|---|
| FE100 | anything not listed under [Accepted constructs](#accepted-constructs) | `interface bus_if; … endinterface` | `unsupported SystemVerilog construct: interface declaration` | not in v1 |
| FE101 | non-ANSI module header | `module m(a, y); input a; output y;` | `unsupported SystemVerilog construct: non-ANSI port list` | deferred; ports must be declared in the header in v1 |
| FE102 | `inout` port | `inout wire pad` | `inout port 'pad' is not supported` | bidirectional nets have no meaning in `comb`; pads belong in `netlist` |
| FE103 | `.*` port connection | `child u(.*);` | `unsupported SystemVerilog construct: wildcard port connection '.*'` | deferred; needs implicit-name lookup rules |
| FE104 | `always_latch`, or an `always` with a level-sensitive event list | `always @(a) y = a & b;` | `level-sensitive event list @(a): use 'always_comb' or 'always @*'` | an incomplete list means different things in simulation and synthesis; v1 rejects every level-sensitive list rather than checking completeness |
| FE105 | an event control that mixes edges and levels, or has more than two edges | `always @(posedge clk or rst)` | `event control must be one clock edge, optionally with one reset edge` | no `seq` op has this meaning |
| FE106 | `#` delays, `wait`, `@` inside a process, `fork` | `assign #2 y = a;` | `delay '#2' is not supported` | timing in RTL is simulation-only; the transition-system model has no delays |
| FE107 | implicit nets: an undeclared name in a port connection or `assign` | `assign y = undeclared;` | `'undeclared' is not declared` | implicit nets hide typos; `` `default_nettype none `` behaviour is always on |
| FE108 | `wor`, `wand`, `tri`, `tri0`, `tri1`, `supply0`, `supply1`, `trireg` nets | `wor bus;` | `net type 'wor' is not supported` | resolved nets need multiple drivers |
| FE109 | `function`, `task` | `function automatic logic f(...)` | `unsupported SystemVerilog construct: function declaration` | deferred to a later issue; inline by hand in v1 |
| FE110 | `**` with a non-constant operand | `y = a ** b;` | `'**' needs constant operands` | no `comb` op; exponentiation hardware is rarely intended |
| FE111 | `packed struct`, `union`, multi-dimensional packed arrays | `logic [3:0][7:0] w;` | `unsupported SystemVerilog construct: multi-dimensional packed array` | deferred; `hw` has the types, the import does not lower them yet |
| FE112 | more than one unpacked dimension, or an unpacked port | `logic [7:0] m [4][4];` | `unsupported SystemVerilog construct: multi-dimensional unpacked array` | deferred |
| FE113 | procedural `for`, `while`, `repeat`, `do`, `forever` inside a process | `always_comb for (int i=0;i<4;i++) …` | `unsupported SystemVerilog construct: procedural loop` | deferred; use a generate loop in v1 |
| FE114 | `package`, `import`, `$unit` declarations | `import pkg::*;` | `unsupported SystemVerilog construct: package import` | deferred |
| FE115 | `real`, `shortreal`, `string`, `chandle`, `event`, classes, dynamic and associative arrays, queues | `real r;` | `type 'real' is not synthesizable` | not hardware data |
| FE116 | `inside`, streaming operators `{<<{}}`, `++`, `--`, assignment operators `+=` | `y = a inside {1, 2};` | `unsupported SystemVerilog construct: inside operator` | deferred |
| FE117 | assertions, `assume`, `cover`, `property`, `sequence`, `checker` | `assert property (@(posedge clk) a);` | `unsupported SystemVerilog construct: concurrent assertion` | dropping them would silently lose intent; a `verif` lowering is future work |
| FE118 | system tasks other than `$signed`, `$unsigned`, `$clog2`, `$bits` | `$display("x");` | `system task '$display' is not supported` | simulation-only |
| FE119 | user-defined primitives, gate primitives, `specify` blocks | `and g1(y, a, b);` | `unsupported SystemVerilog construct: gate primitive` | deferred; write the expression instead |
| FE120 | `initial` and `final` blocks, including `$readmemh` | `initial count = 0;` | `'initial' block is not supported` | no reset-free initial state in the model (see D3) |
| FE121 | `force`, `release`, `assign`/`deassign` in a process | `force y = 0;` | `unsupported SystemVerilog construct: procedural force` | simulation-only |

### FE2xx: 4-state policy

| Code | Example | Expected message |
|---|---|---|
| FE201 | `y = 4'b10x1;` (accepted, shown for the attribute) | no error; the constant is `4'b1001` with `x_assumed` |
| FE202 | `if (a == 4'bxx00) …` | `x/z bits in a constant used as a comparison operand` |
| FE203 | `case (s) 2'b1x: …` | `x/z in a 'case' item; did you mean 'casez'?` |
| FE204 | `if (a === b) …` | `'===' compares x/z and is not supported in synthesizable code` |
| FE205 | `assign y = en ? a : 'z;` | `driving 'z' (tri-state) is not supported` |

FE201 is a reserved code for the `x_assumed` note, so that tests can find
every place the policy picked a value.

### FE3xx: drivers and processes

| Code | Example | Expected message |
|---|---|---|
| FE301 | `assign y = a;` and `always_comb y = b;` | `'y' has more than one driver` (both locations) |
| FE302 | `logic t; assign y = t;` | `'t' is read but never driven` |
| FE303 | `assign a = b; assign b = a;` | `combinational loop: a -> b -> a` |
| FE304 | `always_comb if (en) y = a;` | `inferred latch: 'y' is not assigned when '!(en)'` |
| FE305 | `always_comb begin y = y + 1; end` | `'y' is read before it is assigned in a combinational process (latch)` |
| FE306 | `always_comb y <= a;` | `nonblocking assignment in a combinational process` |
| FE307 | `always_ff @(posedge clk) begin t = a; end` with `t` read elsewhere | `blocking assignment to 't' in a sequential process; 't' is read outside it` |

### FE4xx: clocks and resets

| Code | Example | Expected message |
|---|---|---|
| FE401 | `assign gclk = clk & en; always_ff @(posedge gclk) …` | `clock 'gclk' is not a top-level input port` |
| FE402 | `assign y = clk;` | `clock 'clk' is used as data` |
| FE403 | `always_ff @(negedge clk) …` | `falling-edge clock 'clk' is not supported in v1` |
| FE404 | processes on `posedge clk_a` and `posedge clk_b` | `more than one clock (clk_a, clk_b) is not supported in v1` |
| FE405 | config `clock = "clk"`, process on `posedge sys_clk` | `config names clock 'clk', but the design is clocked by 'sys_clk'` |
| FE406 | `always_ff @(posedge clk or negedge rst_n) if (rst_n) …` | `reset 'rst_n' is active low (negedge) but tested active high` |
| FE407 | `if (!rst_n) q <= d;` | `reset value of 'q' is not a constant` |
| FE408 | async reset `rst_n` also in `assign y = rst_n & a;` | `reset 'rst_n' is used as data` |
| FE409 | config `reset = "srst"`, `srst` is an internal signal | `declared reset 'srst' is not a top-level input port` |
| FE410 | declared sync reset tested inside another `if` | `declared reset 'rst' must be tested by the outermost 'if' of the process` |
| FE411 | config `reset_kind = "async"`, but no reset edge | `config says 'rst_n' is an asynchronous reset, but no process has it in its event control` |
| FE412 | `if (!rst_n) y <= '0; else begin y <= a; z <= a; end` (`z` is not reset) | `register 'z' is not reset, but its process has reset 'rst_n'` (until D1 is decided) |

### FE5xx: memories and arrays

| Code | Example | Expected message |
|---|---|---|
| FE501 | `m[wa] <= d;` in two different `always_ff` processes | `memory 'm' is written by more than one process` |
| FE502 | `if (rst) m[i] <= '0;` | `memory 'm' cannot be reset` |
| FE503 | `assign q = m[ra];` with `m` written at a dynamic index | `memory 'm' may only be read by a nonblocking assignment of the whole word in a clocked process` (until D2 is decided) |
| FE504 | two writes to `m` in one process | `memory 'm' is written more than once in a process; v1 supports one write port` |
| FE505 | `q <= m[ra];` where `q` is also reset | `'q' is assigned from a memory read and is also reset; this is not supported in v1` |

### FE6xx: elaboration and hierarchy

| Code | Example | Expected message |
|---|---|---|
| FE601 | `parameter N = M;` with `M` undefined | `parameter 'N' does not evaluate to a constant` |
| FE602 | `for (genvar i = 0; i >= 0; i++)` | `generate loop does not terminate within <limit> iterations` |
| FE603 | two modules that nothing instantiates, no `--top` | `cannot choose a top module: 'a', 'b'; use --top` |
| FE604 | `missing u(.a(x));` | `module 'missing' is not defined` |
| FE605 | `module m; m u(); endmodule` | `module 'm' instantiates itself (m -> m)` |
| FE606 | `child u(.y(y));` where `child` has input `a` | `input port 'a' of instance 'u' is not connected` |

### FE7xx: widths and literals

| Code | Example | Expected message |
|---|---|---|
| FE701 | `logic [7:0] v; y = v[9];` | `constant select [9] is outside 'v[7:0]'` |
| FE702 | `4'h1F` | `literal 'h1F does not fit in 4 bits` |
| FE703 | `logic [0:0] v [0];`, or a width of zero after elaboration | `'v' has width 0` |

FE702 is an error and not a truncating warning. The standard truncates such
a literal with a warning, but that is almost always a mistake, and the error
is cheap to fix in the source.

## Corpus coverage

Every construct the corpus uses is accepted. The table lists the ones that
need a specific rule above.

| Design | Construct | Rule |
|---|---|---|
| R1 | `parameter int WIDTH`, `WIDTH'(1)`, `'0` | [Parameters](#parameters), size cast, fill literal |
| R1 | sync reset with priority over enable | [Resets](#resets) (declared sync reset) |
| R2 | `$clog2`, `localparam`, `$signed(a) >>> shamt`, `$signed(a) < $signed(b)` | [Widths and signedness](#widths-and-signedness) |
| R2 | `unique case` with `default` | [Case statements](#case-statements) |
| R2 | register with no reset | `seq.compreg`; the value before the first edge is undefined |
| R3 | `logic [WIDTH-1:0] mem[DEPTH]` written at `wr_ptr` | [Memories and arrays](#memories-and-arrays), memory |
| R3 | `rdata <= mem[rd_ptr]` under `if (do_pop)` | synchronous read port with an enable (decision D3) |
| R3 | `rdata` assigned only in the `else` of the sync reset | not reset, holds during reset (decision D1) |
| R3 | `case ({do_push, do_pop})` | [Case statements](#case-statements) |
| R4 | `typedef enum logic [1:0]` | [Types](#types) |
| R4 | `@(posedge clk or negedge rst_n)`, `if (!rst_n)` | [Resets](#resets) (asynchronous) |
| R4 | `data[bit_idx] <= rx_s`, `shift[bit_idx+3'd1]` | [Selects and indices](#selects-and-indices) |
| R4 | `.clk, .rst_n` implicit named connections, `#(.CLKS_PER_BIT(...))` | [Hierarchy](#hierarchy) |
| R5 | `localparam logic [6:0] OP = ...` | [Parameters](#parameters) |
| R5 | `for (genvar i = 1; ...)` without `generate` | [Parameters](#parameters) |
| R5 | `regs[NREGS]`: `assign regs[0] = '0` and one process per element | [Drivers](#drivers), array of registers |
| R5 | `regs[rs1]` combinational read | array of registers, mux tree |
| R5 | `wb_rd`, `wb_data` not reset, in the `else` of the sync reset | holds during reset (decision D1) |

## Relationship to the parser work

- On the branch `bin-parser`, `v-parser` implements this contract as a
  mold-style parallel pipeline on the `sv-parser` crate, and imports R1–R5.
  Its corpus test checks the import against Verilator traces cycle by cycle.
  [systemverilog_parser_specification.md](systemverilog_parser_specification.md)
  describes it, including where it is narrower than this document.
- This contract does not depend on the parser. The choice between
  `v-parser` and slang (issue 002) changes how the syntax tree is produced,
  not what it means after import.
- [systemverilog_parser_specification.md](systemverilog_parser_specification.md)
  describes what the current parser recognizes, which is not the same thing.
  Where it and this document disagree about the **accepted language**, this
  document wins. A change that widens the accepted subset updates this
  document in the same change.

## Open decisions

These must be decided before the issue named in each row starts. Each has a
recommendation.

**D1. Registers that are not reset in a process with a reset (needed by 005;
affects R3 and R5).** Such a register keeps its value while reset is
asserted, so its next-state logic reads the reset as data. A `!seq.reset`
value cannot be read as data (type classes, audit H5).
*Recommendation:* add one explicit op, `seq.reset_asserted(reset) -> i1`,
which gives 1 while the reset is active and takes polarity from an attribute.
It *reads* a reset. It does not create one, so the H8 rule (no resets
fabricated from data) still holds. The alternative of typing a synchronous
reset as `i1` loses the reset identity that issue 020 needs.
Rewriting R3 and R5 is not an acceptable alternative, because this idiom is
common in real RTL.

**D2. Combinational reads of a memory (needed by 006).** `seq.hlmem_read` is
synchronous only. *Recommendation:* reject them in v1 (FE503), as written
above. Arrays written only at constant indices already cover R5. Adding an
asynchronous read port is a `seq` change with its own contract, and it
interacts with SRAM macro mapping.

**D3. Read enables on memory read ports (needed by 006; affects R3).** R3
reads `mem[rd_ptr]` only when `do_pop`, and `rdata` holds otherwise.
`seq.hlmem_read` has no enable. *Recommendation:* import it as a
`seq.hlmem_read` and a `seq.compreg` hold register selected by the delayed
enable, or add an `enable` operand to `seq.hlmem_read`. The second keeps the
memory abstraction and maps directly to SRAM ports, so it is preferred.
Issue 006 decides. Until then, `v-parser` implements the first option, which
needs no `seq` change: a read port, plus a register holding the read enable
and a register holding the other value (`<name>$rd_sel`, `<name>$rd_hold`).

**D4. Initial values (needed by 007).** `initial` blocks and `$readmemh` are
rejected (FE120), so unreset state is undefined. Some FPGA-style designs
depend on initial values. *Recommendation:* keep the rejection for M1, whose
target is an ASIC, where initial values do not exist.

## Known limitations and future work

- One clock, rising edge only. Multi-clock designs need clock-domain identity
  (audit M4, issue 043).
- Hierarchy is flattened by default. `--keep-hierarchy` keeps it. Parallel
  and incremental compilation of the hierarchy is issue 047.
- Multiple drivers are checked per variable, not per bit. A design that
  drives bits of one vector from different processes must be split by hand.
- Functions, tasks, packages, structs, procedural loops and interfaces are
  deferred (FE109–FE116). They are the most common reasons real RTL fails
  this subset, and issue 046 covers them.
- Assertions are rejected, not lowered (FE117).
- Latches are rejected. A `synth.latch` with its own contract may come later
  ([synth_dialect.md](synth_dialect.md)).
- A continuous assignment must drive a whole variable (or an array element):
  `assign y[3:0] = ...` is FE100. Procedural partial assignments are accepted.
- A memory has at most one write per process (FE504), and a memory read must
  be the whole right-hand side of a `<=` to a whole variable (FE503).
- A declared synchronous reset applies to the top module's processes. In a
  child module, the same reset is ordinary logic (same behaviour, no
  `seq.firreg`).
- A dynamic indexed part-select (`v[i +: 4]`) is supported on descending
  vectors only (`[msb:lsb]` with `msb >= lsb`).
