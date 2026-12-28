# `netlist` Dialect Specification

Status: **partly implemented**, in `src/netlist/` (feature `netlist`).

| Part | Status |
|---|---|
| `netlist.library`, `cell_def`, `yield` and their verifiers | implemented (`library.rs`, `attributes.rs`) |
| `netlist.cell`, `netlist.tie` and their verifiers | implemented (`cell.rs`, `tie.rs`) |
| Checks of a module: partially and fully mapped | implemented (`check_netlist`, `is_fully_mapped`) |
| Reading the cells of a Liberty file | implemented (`read_liberty`), see [Reading Liberty](#reading-liberty) |
| Mapping combinational logic with ABC | implemented (`map_with_abc`), see [Mapping with ABC](#mapping-with-abc) |
| Mapping combinational logic without ABC, for the least area | implemented (`map_for_area`), see [The cover](#the-cover) |
| The same for the least delay | implemented (`map_for_delay`), see [Covering for delay](#covering-for-delay) |
| Timing analysis | implemented (`Timer`), see [Timing](#timing) |
| Drive strengths, and the limits of the library | implemented (`size_cells`), see [Sizing](#sizing) |
| Mapping registers to flops | implemented (`map_registers`), see [Mapping registers](#mapping-registers) |
| Flops with an enable, scan flops and clock gates | implemented (`map_enables`, `RegisterOptions`, `map_clock_gates`), see [Mapping registers](#mapping-registers) |
| Mapping constants to tie cells, and buffering | implemented (`map_ties`, `buffer_fanout`), see [Constants and fanout](#constants-and-fanout) |
| Writing the Verilog netlist | implemented (`write_verilog`), see [The Verilog netlist](#the-verilog-netlist) |
| Timing constraints (SDC) | implemented (`write_sdc`), see [Timing constraints](#timing-constraints) |
| Expansion to `synth` | implemented (`expand_cells`), see [Expansion](#expansion) |
| `placement`, the `model` of a macro | not implemented: nothing produces or reads them yet |

The examples below use a short notation. The printed form is the generic one
of `pliron`; `fuzz/seeds/parse_verify/netlist_ops.pliron` is a complete design.

Related documents: [synth_dialect.md](synth_dialect.md) (the layer above),
[plans/technology_mapping_workplan.md](plans/technology_mapping_workplan.md),
[plans/gdsii_flow_workplan.md](plans/gdsii_flow_workplan.md).

---

## Overview

`netlist` is a **technology-mapped structural netlist**: instances of cells
from a specific standard-cell library (and of hard macros such as SRAMs),
connected by nets. It is the last layer this project owns before the design
is handed to physical implementation (OpenROAD, or a commercial
place-and-route tool), which produces GDSII.

```text
hw/comb/seq ─► synth ─► netlist ─► gate-level netlist / DEF ─► P&R ─► GDSII
                          ▲
                    this document
```

A `netlist` module answers *what is built, and from which parts*. It does not
describe what the circuit computes. Behaviour comes only from the cell
library's definition of each cell.

## Design goals

1. **Library-exact.** Every instance refers to a cell that exists in the
   loaded library, with the right pins and directions, so the emitted netlist
   is accepted by place-and-route and LVS with no further mapping.
2. **Checkable.** A cell's logic function is stored in the IR, so the mapped
   netlist can be re-expressed as `synth` and checked for equivalence with the
   pre-mapping design inside this project.
3. **Clock and reset aware.** Clock, reset and scan pins are typed, so
   clock-tree synthesis, timing analysis and DFT can find them without
   heuristics.
4. **Instance identity.** Every instance has a stable symbol name. ECOs,
   timing reports, LVS and placement refer to it.

## Non-goals

- Placement, routing, parasitics. Those live in the physical database
  (OpenDB/DEF). Physical *constraints* may be attached as attributes
  (see "Attributes").
- Timing models. Delay tables stay in the Liberty file. The IR keeps a
  reference to it, not a copy.
- Behavioural or word-level logic. A `comb` or `synth` op in a module in
  `netlist` form is illegal.
- Analog or mixed-signal netlists.

## Abstraction level

> A `netlist.cell` operation means *one placed-and-routable instance of library
> cell C, with its pins connected to the given nets*, at the abstraction level
> of a technology-mapped gate netlist.

It does **not** mean a Boolean function that may be freely restructured. Two
instances of the same cell with the same inputs are **two physical objects**.
Merging them is a sizing or area decision, not a canonicalization, and it is
illegal unless a pass explicitly asks for it (AGENTS.md §13, §41.13).

## Semantic model

- **Values** are nets. An SSA value of type `i1` is a single-bit net with
  exactly **one driver**: a cell output pin, a module input port or a tie cell.
  Fanout is any number of uses.
- **Structure**: `hw.module` (as container) → `netlist.cell` instances → nets.
- **Behaviour**: the transition system is obtained by replacing each cell
  instance with its library function (`F`, `G` as in the `synth`
  semantic model), with sequential cells as state elements.
- **Identity**: a cell instance's identity is its `instance` symbol, not its
  SSA position.

## Type system

| Type | Meaning |
|---|---|
| builtin `i1` | a single-bit net carrying a 2-state value |
| `!seq.clock` | a net that feeds only clock pins (or clock-tree cells) |
| `!seq.reset` | a net that feeds only async set/reset pins |

A module port keeps its type `!seq.reset` also when logic reads it. `seq.from_reset`
and `seq.to_reset` give the same net the other type. They are not cells and make no
hardware: in the emitted netlist both ends are one wire.

Every net on a cell is a bit, as in a Verilog gate-level netlist. A word (`iN`) is only
a bundle of nets, and exists only at a port of the module or of an instance. There,
`comb.extract` takes a bit out of it and `comb.concat` puts it together. Neither is
logic: in the emitted netlist they are the `[3]` of a port `a[3]`.

## Operations

### `netlist.library`

**Purpose.** Declares a cell library. It is a symbol table of `netlist.cell_def`
operations.

**Attributes.**

| Name | Type | Category | Meaning |
|---|---|---|---|
| `sym_name` | symbol | identity | library name, for example `sky130_fd_sc_hd` |
| `liberty_files` | array of string | code-gen | paths of the Liberty files the definitions came from, one per corner |
| `lef_files` | array of string | code-gen | physical abstracts, passed through to place-and-route |
| `default_corner` | string | semantic for timing | the corner used when no corner is named |

**Regions.** One graph region holding only `netlist.cell_def` ops.

**Verification.** Cell definition names are unique.

### `netlist.cell_def`

**Purpose.** Describes one library cell: its interface, its logic function and
its class.

**Attributes.**

| Name | Type | Category | Meaning |
|---|---|---|---|
| `sym_name` | symbol | identity | cell name, for example `sky130_fd_sc_hd__nand2_1` |
| `pins` | array of `{name, direction, kind}` | semantic | `direction ∈ {input, output, inout}`; `kind ∈ {data, clock, async_reset, async_set, scan_in, scan_enable, power, ground}` |
| `class` | enum | semantic | `combinational`, `flop`, `latch`, `tie`, `buffer`, `clock_gate`, `macro`, `physical_only` (fill, tap, decap) |
| `flop` | struct | semantic | for a flop: how its state behaves (see below) |
| `area` | float | optimization (target-specific) | area from Liberty, in µm² |
| `dont_use` | bool | optimization | the mapper must not choose this cell |

**Regions.**
- `combinational` cells have one region whose block arguments are the input
  pins. It computes each output pin with `synth.and_inv` and `hw.constant`, and
  ends with a `netlist.yield` of the outputs, in pin order. This is the cell's
  **function**, derived from the Liberty `function` attribute. Every value is a
  single bit, so no routing op is needed.
- `buffer` cells yield their input, and `tie` cells yield constants.
- `flop` cells have a region giving the next state. Its arguments are the data
  and scan inputs in pin order, then the current state, which a flop with an
  enable needs. The clock and the asynchronous pins are not arguments, because
  they act on the state directly.
- `latch`, `clock_gate`, `macro` and `physical_only` cells have no function
  region. They are black boxes with pins (see "Black boxes").

**The `flop` attribute** holds the clock `edge` (`Rising` or `Falling`), the
`clear` and `preset` pins with the level at which each is active, and for each
output pin whether it shows the state (Q) or its inverse (QN):

```text
if clear is active:        state := 0        (at once)
else if preset is active:  state := 1        (at once)
at the clock edge:         state := next_state(inputs, state)
```

While both are active the state is **undefined**. Liberty can say more
(`clear_preset_var1`), which `read_liberty` drops: the definition then promises
less than the cell does, which is safe.

Supply pins (`power`, `ground`) are listed, but have no argument and no net.

**Verification.**
- Pin names are unique.
- The function region's arguments and yields match the input and output pins.
- An `inout` pin is a supply, or belongs to a macro. Scan pins are inputs.
- `combinational`: inputs and outputs, all for data.
- `buffer`: one input and one output of the same kind. A buffer between two
  clock pins keeps the net a clock.
- `tie`: only outputs, all for data.
- `flop` and `latch`: exactly one `clock` pin, and outputs for data.
- `clock_gate`: exactly one clock input, and one output, a clock.
- `physical_only`: no output.
- `flop` is present exactly on flops. Its `clear` and `preset` are the only
  pins of kind `async_reset` and `async_set`, and it describes every output.
- A function region holds only `synth.and_inv` and `hw.constant`, so it has no
  state, and it has no cycle.

### `netlist.cell`

**Purpose.** One instance of a library cell.

**Semantics.** The output nets are the cell function applied to the input nets.
For sequential cells, the outputs follow the state register defined by the
cell's `flop` description, clocked by the net on its clock pin.

**Operands.** One per input (and scan) pin, in `cell_def` pin order.

**Results.** One per output pin, in `cell_def` pin order.

**Attributes.**

| Name | Type | Category | Meaning |
|---|---|---|---|
| `cell` | symbol ref (`@lib::@cell`) | semantic | the cell definition |
| `instance` | symbol | identity | instance name, unique in the module |
| `dont_touch` | bool | optimization | sizing and buffering may not change it |
| `placement` | optional `{x, y, orient, fixed}` | physical | a placement constraint, passed through to DEF (not implemented) |

The source construct a cell came from is the location of the op, not an
attribute.

**Verification.**
- `cell` resolves to a `cell_def` in a loaded library.
- The operand and result counts and kinds match the pins: a clock pin operand
  must be `!seq.clock`, an async reset pin `!seq.reset`, other pins `i1`.
- `instance` is unique in the enclosing module.
- The cell is not `dont_use` in a fully mapped netlist. A partially mapped one
  may hold such a cell.
- A cell with an `inout` signal pin cannot be instantiated yet.

The op alone does not know its definition. Its nets are checked against the
pins when a symbol table that holds the library is verified, and by
`check_netlist`, which is given the libraries. Unique instance names, `dont_use`
and cycles are properties of the module, so only `check_netlist` checks them.

**Canonicalization.** None by default. Instance identity must be preserved.
Cleanup passes are explicit: removing cells with no fanout that are not
`dont_touch`, or buffer collapsing when the user asks for it.

**Example.**
```text
%y = netlist.cell @sky130_fd_sc_hd::@sky130_fd_sc_hd__nand2_1 (%a, %b)
       {instance = @u_nand_17} : (i1, i1) -> i1
%q = netlist.cell @sky130_fd_sc_hd::@sky130_fd_sc_hd__dfrtp_1 (%clk, %d, %rst_n)
       {instance = @u_state_reg_0} : (!seq.clock, i1, !seq.reset) -> i1
```

**Non-example.**
```text
%y = netlist.cell @sky130_fd_sc_hd::@sky130_fd_sc_hd__nand2_1 (%a)
       {instance = @u0} : (i1) -> i1
// error: cell nand2_1 has 2 input pins (A, B), got 1 operand
```

### `netlist.tie`

**Purpose.** Constant 0 or 1. It is mapped to the library's tie-high or
tie-low cell, or to a direct connection to a supply when the flow allows it.

**Attributes.** `tie_value: bool`; optionally `tie_cell` (the tie cell to use)
together with `tie_instance` (the name of the instance that this makes). The
names have a prefix because attribute names are global in `pliron`.

The net is on the first output of the cell that has the value, so one
`netlist.tie` makes one instance, and the other outputs of its cell stay open.

**Verification.** `tie_cell` and `tie_instance` come together. The cell is of
class `tie` and has an output with the value. In *fully mapped* form, every
`netlist.tie` has a `tie_cell`.

### `netlist.yield`

The terminator of `cell_def` function regions. Its operands are the outputs, or
for a flop the next state.

## Hierarchy

A `netlist`-form design is a set of `hw.module`s that contain only `netlist`
ops, `hw.instance` (sub-modules), and the module's ports. Hard macros are
`netlist.cell` instances of `class = macro`, **not** `hw.instance`, because
place-and-route treats them as library cells with LEF abstracts. This depends
on `hw.module` having real output signatures (audit finding M3).

## Black boxes and macros

SRAMs, PLLs, IO pads and analog IP are `class = macro` cells. Their
`cell_def`s have pins but no function region. To keep the design checkable:
- a macro may carry a `model` attribute that refers to a behavioural
  `hw.module` (for example the `seq.hlmem` it came from), used for simulation
  and for equivalence checking with the macro treated as a cut point;
- equivalence checking treats the macro's outputs as free inputs and its
  inputs as extra outputs, unless a model is given (AGENTS.md §33).

## Timing model

`netlist` carries **no** timing numbers. Timing comes from the Liberty files
named by the library ([`read_timing`](#timing-tables)), plus constraints (SDC) that are generated from `seq`
clock information (see the GDSII work plan, task P-1). A `netlist` module plus
its library plus the SDC is a complete input for static timing analysis.

## Verification rules (summary)

| Level | Rule |
|---|---|
| Structural | every cell resolves; pins match; instance names are unique; nets are single-bit |
| Structural | one driver per net (guaranteed by SSA) |
| Semantic | no combinational loop through `combinational`, `buffer` and `clock_gate` cells (classified by `class`, not by name) |
| Semantic | clock pins are driven only by clock nets (from ports, clock buffers or clock gates) |
| Semantic | no combinational loop through a flop's asynchronous pins, which reach its outputs without a clock edge |
| Target legality | no `dont_use` cells; every tie mapped; every macro has a LEF (checked before handoff) |

## Canonical forms

1. **Partially mapped** (`NetlistForm::Partial`): `netlist.cell` mixed with
   leftover `synth.and_inv`, `hw.constant`, `seq.compreg` and `seq.firreg`. This
   is legal only between mapping passes. Registers may have words, like ports.
2. **Fully mapped** (`NetlistForm::Mapped`): only `netlist.cell`, `netlist.tie`
   with a cell, `hw.instance` and ports, the wiring next to them (`comb.extract`,
   `comb.concat`, `seq.from_reset`, `seq.to_reset`), and no `dont_use` cells. This is the
   handoff contract.

`check_netlist` checks either form. The names of cells, ties and `hw.instance`s
are different from each other in both.

## Lowering

### Into `netlist`

From strict-AIG `synth` form, by technology mapping (combinational cones →
cells) and register mapping (`seq.firreg` / `compreg` → flop cells, chosen by
reset style, polarity and enable). See
[plans/technology_mapping_workplan.md](plans/technology_mapping_workplan.md).

**What is preserved:**
- the function of every output and register input (proved by checking the
  re-expanded netlist against the original);
- registers, with their clock domain and reset kind;
- port names and order;
- source locations, through `origin`.

**What is discarded:** the AIG structure.

**Preconditions:**
- the design is in strict AIG form;
- every register has a library flop that implements its reset style;
- memories are already macros or flops.

### Out of `netlist`

- **Gate-level Verilog netlist** (the handoff format), by `write_verilog`. See
  [The Verilog netlist](#the-verilog-netlist).
- **DEF / OpenDB** (later): instances, nets and placement constraints, written
  directly into OpenROAD's database.
- **Back to `synth`**, for checking: replace each cell with its function region
  (expansion), then check combinational equivalence against the pre-mapping
  `synth` module.

## Examples

**Minimal: a 2-input XOR mapped to NAND2 cells**
```text
hw.module @xor2(%a: i1, %b: i1) -> (y: i1) {
  %n1 = netlist.cell @lib::@nand2_1 (%a, %b)  {instance = @u1} : (i1, i1) -> i1
  %n2 = netlist.cell @lib::@nand2_1 (%a, %n1) {instance = @u2} : (i1, i1) -> i1
  %n3 = netlist.cell @lib::@nand2_1 (%b, %n1) {instance = @u3} : (i1, i1) -> i1
  %y  = netlist.cell @lib::@nand2_1 (%n2, %n3) {instance = @u4} : (i1, i1) -> i1
  hw.output %y : i1
}
```

**Emitted handoff (gate-level Verilog)**
```verilog
module xor2 (
  input a,
  input b,
  output y
);
  wire n1;
  wire n2;
  wire n3;
  nand2_1 u1 (.A(a), .B(b), .Y(n1));
  nand2_1 u2 (.A(a), .B(n1), .Y(n2));
  nand2_1 u3 (.A(b), .B(n1), .Y(n3));
  nand2_1 u4 (.A(n2), .B(n3), .Y(y));
endmodule
```

## Reading Liberty

`read_liberty(ctx, name, text)` turns a Liberty file into a `netlist.library`. It
reads what a cell *is*: its pins, `function`, `ff` group, `area` and `dont_use`.
Delays are not part of the IR: see [Timing tables](#timing-tables).

| Liberty | `netlist.cell_def` |
|---|---|
| `function` of an output | the function region, as `synth.and_inv` ops |
| `ff` group | class `flop`; `next_state` is the function region, and `clocked_on`, `clear` and `preset` give the `flop` attribute |
| `latch` group | class `latch`, without a function |
| `clock_gating_integrated_cell`, `latch_posedge...` only | class `clock_gate` |
| no signal outputs (fill, tap, decap, antenna diode) | class `physical_only` |
| behaviour that a definition cannot describe | class `macro`: a black box with its pins |

- **Black boxes are reported**, with the reason, in `Liberty::black_boxes`. In
  `sky130_fd_sc_hd` these are the 13 tri-state cells (`ebuf*`, `einv*`).
- **Wrong pins are an error**, with the line. A cell whose pins are not known
  cannot even be a black box.
- **Dropped:** `clear_preset_var1` and `clear_preset_var2`, all power and noise
  data.
- The caller sets `liberty_files`, as the reader sees only the text.

The test `tools/irsim/tests/liberty.rs` loads all 428 cells of
`sky130_fd_sc_hd` in three corners, and compares each function with an
independent evaluation of its string, for every input.
These files never use `^`, so the unit tests of the reader cover it.

### Timing tables

`read_timing(text)` reads the timing of the same file into a `LibraryTiming`, which is plain data
beside the library. A library has one description of what its cells do, but other delays in each corner.

| Data | Meaning |
|---|---|
| `PinTiming::capacitance` | the load of the pin on its driver, in pF; also apart for a rising and a falling edge |
| `max_capacitance`, `max_transition` | the limits of the pin, in pF and ns |
| `TimingArc` | from which pin, `ArcKind` (`timing_type`), `Sense`, and the `when` condition |
| `ArcTables::Delay` | delay and output slew, by input slew and output load, for each edge of the output |
| `ArcTables::Check` | setup, hold and so on, by the slew of the clock and that of the data |

- **Between the points of a table** a value is interpolated linearly in both directions. Outside, the
  nearest part of the table is continued in a straight line, as OpenSTA does.
- **Units are converted** to ns and pF. An unknown unit, or a table by other variables than slew and load,
  is an error: its values would be misunderstood.
- **Conditions are kept as text.** Without knowledge of the other inputs, use the largest delay of the arcs.
- **Not read:** power, noise, wire loads, current-source models (CCS), and the minimum pulse width given as
  an attribute.

`tools/irsim/tests/delays.rs` compares the delay and slew of every combinational cell with OpenSTA, in
three corners.

## Gates by function

A mapper asks which cells can compute a function. `GateSet::new(ctx, library)` answers by *NPN class*: the
functions that become equal by reordering the inputs, and by inverting inputs or the output.

```text
cell function ──► TruthTable ──► NpnClass::of ──► class ──► gates, the cheapest first
function of a cut ──► TruthTable ──► table of functions ──┘   └──► Connection: which input drives which pin,
                                                              and where an inverter is needed
```

- `synth::TruthTable` holds a function of up to 16 inputs. `NpnClass::of` is exact, and takes up to 6: it
  tries every order and inversion, 46,080 steps for 6 inputs.
- **A lookup does not search.** The set lists every function that its gates can compute with inverters: 11,438 for
  the 19 classes of `sky130_fd_sc_hd`. This takes less than a second, once, and a mapper looks up millions.
- Each output of a cell is a gate. A half adder is both an AND and an XOR.
- `GateSet::skipped` lists the cells that are not there, with the reason: `dont_use`, state, or a function
  that is constant or too wide. `dont_use` is read when the set is made.
- `GateSet::matches` gives **one** connection for each gate. A symmetrical function has others that compute the
  same, and that may be faster, as the pins of a cell have different delays.

## The cover

`map_for_area(ctx, module, library, gates, effort)` does the same as [`map_with_abc`](#mapping-with-abc), for the least
area and without another program. `Cover::new` chooses the cells for a graph, and `construct::build`, which both
mappers share, puts them into the module.

A cover is a set of cells such that every output of the graph has a driver, and every input of a cell too. A node can
be there as it is, inverted, or both: these are two nets, and an inverter is a cell like any other.

1. **Sites.** For each node, the [cuts](synth_dialect.md#cuts) whose function a cell can compute. In contrast to
   `GateSet::matches`, each way to invert the inputs is a pattern of its own. For example an XOR can have two inverted
   inputs, and which one is cheaper depends on what is there already.
2. **Area flow.** From the inputs to the outputs, take the cell with the lowest area, plus a part of the area of what it
   reads: a net with three readers counts for a third with each. The number of readers is a guess at first, and then
   comes from the last cover. The cuts are ranked by this cost too.
3. **Exact area.** For each node, take its cell out and put in the one that adds the least to the rest of the cover. So
   the area can only get smaller.

- **Cuts that contain another one are kept** (`CutLimits::redundant`). The inverse of `a ^ b`, from `a`, `b` and
  `!(a & b)`, is an `o21ai`, which is smaller than an XNOR, and the NAND may be there already. On the multiplier `c6288` this saves 11 %.
- **Preserved and discarded:** the same as with ABC. A constant costs nothing in the choice.
- **An error** if the library has no inverter, or no cell for the AND of two inputs. The module is then not changed.

**Limits:**
- **Load and drive strength do not count**, and in `map_for_area` neither does delay.
- **The structure of the graph is taken as it is.** ABC looks for others with `dch`. Without that, ABC needs more
  area than this mapper; with it, less. [Mapping benchmarks](testing.md#mapping-benchmarks) has the numbers. So the flow
  still uses ABC. `synth.choice` is to close this gap.
- **One cell has one output here:** half and full adders are only used for one of theirs.

### Covering for delay

`map_for_delay` makes the fastest cover that it finds, or one that is fast enough for a target. Then it saves area
where there is time left.

```text
register ──clock to output──► cells ──────────► setup──register
   arrival times  ──────────────────►
                  ◄──────────────────  required times
                  slack = required − arrival: may be spent on a smaller cell
```

1. **Arrival.** From the inputs to the outputs, take the cell with which a node has its value first. Rising and
   falling edges have times of their own, as a NOR is slow for one and fast for the other. Of the inputs of a cell that
   can be exchanged, the latest net gets the fastest one. Half of the cuts that stay are the best for delay, and the
   other half for area.
2. **Required.** The slowest output sets the target, unless the caller gives a later one. From the outputs back, each
   net gets the latest time that keeps it.
3. **Less area.** The rounds of area flow and exact area follow, but only take a cell that is in time. So the delay
   never grows.

- **Delays** come from `GateDelays`: the tables of the Liberty file for one slew and one load. **They do not depend on
  the real load**, as that is only known when all cells are chosen. `Cover::delay` is therefore good for comparing
  covers, and OpenSTA has the last word on whether a design is fast enough.
- **Registers** are borders: `DelayGoal::registers` has the delay from the clock to the output, and the setup time. A
  port adds nothing, and an instance of another module is not counted.
- **Not done here:** drive strengths and buffers. A net with many readers is slower than this mapper believes. That is
  for [Sizing](#sizing).

## Timing

`Timer` is a static timing analysis of a mapped module. For each net it finds the latest arrival, the slew and the
required time, for the rising and for the falling edge.

```text
flop: tables(clock slew, load) ─► net: arrival, slew ─► cell: tables(slew, load) ─► … ─► flop: setup(slews)
```

- **Load:** the input capacitances of all readers, plus `wire_load` for each of them. Nothing is placed yet, so
  the wires are an estimate, and their resistance is not counted.
- **Several inputs:** the latest arrival and the largest slew count, even if they come from different inputs. That is
  never too early.
- **Paths** start at a port or a flop, and end there or at the enable of a clock gate. There is one clock, which
  reaches every flop and every clock gate at the same time, also through a gate: the clock tree has to balance that.
  The nets of clocks have no arrival and no limits.
  A path from an asynchronous reset is not timed, as in [the constraints](#timing-constraints). Hold times are not
  checked, as they depend on the clock tree.
- **After a change of one cell**, only the nets that can change are computed again: those that it reads, and what
  comes after them until nothing differs.
- **Limits:** `Timer::violations` lists the outputs that drive more than `max_capacitance`, and the nets with an edge
  slower than `max_transition`.
- **Accuracy:** the delay is that of ABC to 0.01 ps on ISCAS'85, without the cells that have several arcs between two
  pins. For those, such as an XOR, ABC makes one arc of them. `tools/irsim/tests/timer.rs` compares with OpenSTA.

### Sizing

`size_cells` changes only how strong the cells are, and never what they compute: a cell can become another one with the
same pins, class and truth tables. Names do not matter. It works in this order:

1. **Limits.** A cell that breaks one gets the smallest strength that keeps it. If there is none, two buffers share
   the readers of the net. This is done again until every net is within the limits.
2. **Speed.** While the slack is negative, the change that helps the slowest path the most is tried. It stays if
   the whole module gets faster.
3. **Area.** From the outputs back, each cell gets the smallest strength with which no path is late.

- **It is greedy**, so the result need not be the best one.
- **Buffers only fix limits.** They are not used to make a path faster.
- **`dont_touch`** keeps an instance as it is, and `dont_use` a cell of the library out.

## Mapping with ABC

`map_with_abc(ctx, module, library, abc)` replaces every `synth.and_inv` of a
strict AIG by cells. [ABC](https://github.com/berkeley-abc/abc) chooses them, and
runs as a separate program.

```text
module ──cut──► graph.aig ──ABC──► mapped.blif ──resolve──► netlist.cell
   │                                                            │
   └── ports, registers, instances: not changed ────────────────┘
```

1. **Cut.** The graph ends wherever a node meets something else. A bit that a node
   reads from a port, a register or an instance is an input of the graph, and a
   node that anything else reads is an output. ABC therefore sees no register, so
   clocks and resets cannot be lost. AIGER could not express them.
2. **Map.** `read_lib; read_aiger; strash; dch; map; topo; write_blif`. The cells
   that the library marks as `dont_use` are excluded with `-X`.
3. **Resolve.** Each gate is matched to its `netlist.cell_def` by name, and each net
   to its pin by name. All of this is checked before the module changes, so on an
   error it stays as it was.

| Case | Result |
|---|---|
| a node that only passes on a net | the net itself, without a buffer |
| a constant, also one that only ABC finds | a `netlist.tie` without a cell |
| an output pin that ABC leaves open | a result without uses |
| a cell that is not in the library, holds state, or is `dont_use` | an error |

**Preserved:** the function of every root, the ports, and the registers with their
clock and reset. A cell that drives a root has the location of the root.
**Discarded:** the structure of the AIG, and the locations of the nodes inside it:
the other cells have the location of the module.
**Instance names** are `u0`, `u1` and so on, in the order of the BLIF file.

**What the flow must not use** is not in the Liberty files of `sky130_fd_sc_hd`: they
set `dont_use` on no cell. `flow/sky130_fd_sc_hd.dont_use` lists the probe cells and
the low-power cells, and `LibraryOp::mark_dont_use` marks them. Without this a mapper
could take an isolation cell for an ordinary gate.

The test `tools/irsim/tests/map.rs` maps R1–R5, replaces each cell by its
function, and has ABC prove the result equal to the module before mapping.

## Mapping registers

`map_registers(ctx, module, library)` replaces each register by flops, one for each
bit. This project does it itself, because AIGER cannot say how a register resets.

| Register | Flop |
|---|---|
| `seq.compreg` | without asynchronous pins |
| `seq.firreg`, asynchronous, for a bit that resets to 0 | with only a `clear` pin |
| `seq.firreg`, asynchronous, for a bit that resets to 1 | with only a `preset` pin |
| `seq.firreg`, synchronous | an error: `synth::lower_sync_resets` must run first |

So one register can use two kinds of flop.

- **Which flops count:** those that take their input at the rising edge, where `seq`
  registers do, whose next state is exactly the data pin, and which show the state on
  an output. Flops with an enable are for [`map_enables`](#flops-with-an-enable), and those
  with scan pins for [`RegisterOptions`](#scan-flops). Those with both a `clear` and a
  `preset`, whose unused pin would need a tie, are left out. Of the rest the one with the
  smallest `area` is taken, unless it is `dont_use`.
- **Polarity:** a flop whose pin is active at the level of the reset is preferred, also
  if it is larger. Otherwise the smallest inverter adapts the reset, between
  `seq.from_reset` and `seq.to_reset`. All flops on one reset share it.
- **Order of the passes:**

```text
strict AIG ─► lower_sync_resets ─► lower_to_strict_aig ─► map_enables (optional)
           ─► map_with_abc, map_for_area or map_for_delay ─► map_clock_gates ─► map_registers
           ─► map_ties ─► buffer_fanout ─► fully mapped
```

**Preserved:** the clock and the reset of each bit, its reset value, the location, and
the order of the registers. **Names:** bit `k` of register `count` is the instance
`count_reg_k` and the net `count_k`, or `count_reg` and `count` if it is the only bit.
A register without a name gives `flop_k` or `flop`, and not `reg`: the Verilog writer would
escape that keyword, but OpenROAD writes it back without the escape.
**Discarded:** that these bits were one word.
**On an error** the module stays as it was, for example if the library has no flop with
a `preset` pin.

The test `tools/irsim/tests/map.rs` does all of this for R1–R5. It counts that a bit has
an asynchronous reset to 0 or to 1 exactly if it has one in the source, and has ABC
prove that the next states are the same, with each reset as logic.

### Flops with an enable

`map_enables(ctx, module, library, gates, options)` finds the register bits that load a value
or keep their own, and gives them a flop that does this by itself:

```text
next = enable ? data : state        becomes        flop(clock, data, enable)
```

- **It runs before the logic is mapped**, on the strict AIG. Afterwards the multiplexer would
  be hidden in other cells. The mappers therefore accept cells that are there already, and
  treat their pins like those of a register.
- **Only where it is smaller:** the flop must have less area than the flop without an enable
  and the cheapest cells for one multiplexer together. The inverses of the enable and of the
  data count as free, because words share them. The logic must have no other reader, as it
  would stay otherwise.
- **Not in `sky130_fd_sc_hd`:** its flop with an enable has 30.03 µm², but a flop, an `o21ai`
  and a `nand2` have 28.78. With a `mux2` as the measure, which gives 31.28, R3 became 1.7%
  larger and R5 0.1%. The test on R3 therefore takes the complex gates away.
- **All polarities** of the enable and of the data count. An inverse that is needed becomes a
  node, and is mapped with the logic.
- **Whole registers:** if one bit gets an enable, all bits of the register become flops now, so
  that the order of the flops stays that of the registers. Gate G3 pairs them by it.
- **Preserved:** the clock, the reset and the next state of each bit. **Discarded:** that the
  state was logic in front of the register.
- **Not done:** an enable is not looked for behind other logic, such as a synchronous reset
  that comes after the multiplexer.

### Scan flops

`map_registers_with` and `map_enables` take `RegisterOptions { scan }`. With `scan`, only flops
with scan pins are used, and their pins are tied to the level at which the flop works as if it
had none. The function is the same, and the area is larger. Connecting the pins to a chain is
left to a later step.

### Clock gates

`map_clock_gates` replaces each `seq.clock_gate` by the smallest clock gate cell of the library.

- **It never becomes logic.** An AND in the clock could let a glitch through, so a library
  without such a cell is an error, and the module stays as it was.
- **When the enable counts:** the cell samples it while the clock is low, as the op does. The
  reader of Liberty files takes no other kind.
- **A pin for testing** is tied to 0, for which it does nothing.
- **Names:** the gate for a clock `slow` is the instance `slow_gate`.
- **Later steps** leave the net behind it alone, like every clock: no buffer is put there, and
  its load and slew are not checked, because place and route builds the clock tree. The
  constraints name only the clock at the port, as tools follow it through the cell.
- **Proofs:** `expand_cells` turns it back into `seq.clock_gate`. AIGER cannot express one, so
  `module_to_aig` refuses it, and ABC cannot prove such a design.

## Constants and fanout

`map_ties(ctx, module, library)` gives each constant a cell. What is left of
`hw.constant`, for example at an output, first becomes a `netlist.tie` for each value,
with a `comb.concat` for a word. Each tie without a cell then gets the smallest tie cell
with an output of its value. In sky130 that is `conb_1`, whose other output stays open.
Registers must be mapped before, because their reset values are constants that are not
nets.

`buffer_fanout(ctx, module, library, buffer, max_fanout)` puts a tree of buffers on each
net with more than `max_fanout` readers.

- **A reader** is an input pin of a cell, a port of an instance, or an output of the
  module. A net that `seq.from_reset` or `seq.to_reset` gives another type is still one
  net, and so are two extracts of the same bit.
- **In a tree** each reader is equally deep, and the groups differ by at most one reader.
  Who shares a buffer follows only the order in the module, since nothing is known here
  about where the cells will be.
- **Clocks are left alone.** Place and route builds the clock tree, where the arrival
  times matter.
- **The caller names the buffer.** How much a cell can drive is in the timing data of the
  Liberty file, which the IR does not have.

This is a first guess that keeps extreme nets, such as a reset, out of the handoff.
Place and route sizes the buffers and may replace the trees.

**Preserved** by both: the function of each output and register, since a buffer passes its
input on and a tie is the constant. On an error the module stays as it was.

## The Verilog netlist

`write_verilog(ctx, modules, externs, libraries)` gives the text that place and route
reads. Every module must be fully mapped, and every instance must be of a module or an
external module that is given. The cells and external modules are used, not written.

The text contains only:

| | |
|---|---|
| module headers | words appear only here, as `input [7:0] d` |
| `wire n0;` | always a single bit |
| instances | with named connections. A word port of an instance gets its bits, `{n2, n1, n0}` |
| `assign y = n0;` | only if an output port is one more name of a net |

There is no expression with an operator, so precedence cannot go wrong and nothing can
be duplicated (audit findings C3 and H10).

- **`assign`** appears where an input goes straight to an output, and where one net is
  at several outputs. The IR allows both, and a Verilog port cannot be left out. Tools that
  accept no `assign` need a buffer there, which no pass adds yet.
- **Open outputs** are written as `.CO()`, so that a reader sees that nothing was forgotten.
- **Supply pins** are not written. Place and route connects the power.

**Names.** Modules, ports and instances keep their names exactly, because constraints and
reports refer to them. A net is named after the one output it drives, else after its name
in the IR, else `n0`, `n1` and so on. Net names are only hints, so one that is taken gets a
number. An instance with the name of a port is an error, and the mappers avoid it.

**Escaping** (audit finding C9). A name that is not a plain identifier, or is a reserved
word of SystemVerilog, is written as `\u[0] `. The space at the end is part of the syntax. A
name with a space, a control character or a character outside of ASCII could end the
identifier early, so it is an error.

**Preserved:** each instance with its name and cell, and which net is on which pin.
**Dropped:** source locations, `dont_touch`, and whether a net is a clock or a reset. The
[constraints](#timing-constraints) carry the last two.

## Timing constraints

`write_sdc(ctx, module, libraries, timing)` writes the constraints of the top module in the
SDC format, next to its Verilog netlist. The netlist knows which ports are clocks and
which pins are asynchronous. `Timing` adds what it cannot know: the period of each clock, and
the part of it that the logic outside needs. For R4:

```tcl
# Timing constraints of uart.
set_units -time ns
create_clock -name {clk} -period 10.000 [get_ports {clk}]
set_input_delay 2.000 -clock {clk} [all_inputs -no_clocks]
set_output_delay 2.000 -clock {clk} [all_outputs]
set_false_path -from [get_ports {rst_n}]
```

- **Clocks:** one for each input port of type `!seq.clock`, with the name of the port. A
  period that is missing, or given for something else, is an error.
- **I/O delays:** relative to each clock. Which clock a port belongs to is not worked out, so with
  several clocks each port has to meet all of them.
- **Several clocks** count as synchronous to each other. That is the safe assumption, and may
  ask for more than is needed.
- **Asynchronous resets:** an input that only reaches asynchronous pins, directly or through logic, gets
  a false path. One that is also data stays timed, as a false path would hide real paths. The
  text then has a comment that says so.
- **Periods** are whole picoseconds, so no rounding of decimals gets into the text.
- **Names:** a clock or reset port must have a plain name. `*`, `[` or `}` would mean
  something else in Tcl, so such a name is an error.

**The end of an asynchronous reset is not checked.** The false path also removes the recovery and
removal checks. If the reset ends close to a clock edge, some flops can leave it a cycle
before others. The design outside has to release it in step with the clock.

**Not written:** the strength of what drives the inputs, the load at the outputs, clock
uncertainty and latency. They belong to a target, and come with place and route.

## Matching cuts

`GateSet::match_cut(cut)` says what can take the place of the logic between a [cut](synth_dialect.md#cuts) and
its node:

| `CutMatch` | Meaning |
|---|---|
| `Constant(value)` | the node always has this value |
| `Leaf(literal)` | the node is one of the leaves, or its inverse |
| `Gates(gates)` | one of these cells, the cheapest first. `connect` gives the literal for each input of the cell, and says whether its output is the inverse of the node |
| `None` | no cell of the library, not even with inverters |

- **Leaves that make no difference are left out** before the lookup, so redundant logic does not hide a cell.
- **Inverters are not chosen here.** An inverted literal needs one, unless another cell computes that inverse
  anyway. This is up to the choice of the cover.
- **A node can lose its only match** if the cuts are limited, and those that stay have no cell. So the `rank` of a
  mapper must put a cut with a cell before one without. The cut with just the two operands always has one, if the
  library has a NAND or NOR of two inputs.

`tools/irsim/tests/matching.rs` takes the 120,417 different functions of the cuts in the EPFL and ISCAS'85
circuits. It lists in a way of its own what the cells can compute, and a function must be matched exactly if it is
in that list. Each connection is evaluated for every input.

## Expansion

`expand_cells(ctx, module, libraries)` goes back from cells to `synth`, for checking. Logic
cells become `synth.and_inv`, and ties become constants. A flop becomes one register:
`seq.firreg` with an asynchronous reset if it has a clear or a preset, else
`seq.compreg`. An enable becomes logic in front of it. The registers have the order of the flops. A clock gate
becomes `seq.clock_gate`.

- **Preserved:** the function of every output and register, and the kind, polarity and
  value of each reset.
- **Dropped:** which cells there were, their instance names and `dont_touch`.
- **Errors:** a cell without a function (latch, macro), a clock gate whose pin for testing is not
  tied to 0, a flop of the falling edge, and one with both a clear and a preset. The module is then not changed.

## Gate G3

The netlist is proved equal in two ways, for all of R1–R5:

| Compares | With | Test |
|---|---|---|
| the netlist in the IR, expanded | the strict AIG before mapping | `tools/irsim/tests/map.rs` |
| the written Verilog, read by Yosys with the cell models of sky130 | the source Verilog, read by Yosys | `tools/irsim/tests/g3.rs` |

The second one uses none of our code to read either side, so it also finds an error in
the importer, the Liberty reader or `write_verilog`. The first one shows which half is
wrong when the second one fails.

- **Why not `eqy`?** The plan named it. It pairs registers by name, but R3 has three
  registers where the source has one. The equations of gate G2 allow for that.
- **A second solver.** ABC chooses the cells and also proves the result. For R1–R4 the SAT solver
  of Yosys has to agree. For R5 it did not finish in 85 seconds, so that proof rests on ABC alone.
- **Limits.** `flow/sky130_primitives.v` stands in for six primitives that Yosys cannot
  read. The proof is about logic values at clock edges, and says nothing about timing.

## Known limitations

- `map_with_abc` does not choose drive strengths for the load of a net, and does not
  limit fanout, which `buffer_fanout` does later. ABC's `map` chose no cell with two outputs, such as an adder cell,
  for R1–R5.

- No path is followed through latches and macros, so a loop through a
  transparent latch, or through combinational paths of a macro, is not found.
- The verifier of `hw.module` follows no path through a `netlist.cell`, because
  it does not know the library. Only `check_netlist` finds such loops.
- `map_registers` uses no flops of a falling edge, and none for their `QN` output.
- Synchronizers are not mapped, as `seq` has no ops for them yet. A cell can be kept with
  `dont_touch`.
- `buffer_fanout` counts readers, not their capacitance. A word that goes straight from an
  input to an output port counts as no reader of its bits.
- That each macro has a LEF is not checked.
- No `inout` pins on internal cells in v1 (IO pads are macros).
- No power pins in the logical netlist. Power is connected by place-and-route
  (PDN). Power-aware flows (UPF) need explicit supply nets later.

## Design rationale

- **Why are words allowed at ports?** An earlier draft split each port into bits and
  recorded the bus as an attribute. That would change the interface of the module, so
  every instance and every testbench would have to follow. The word at the port says
  the same without a second description that could disagree.

- **Why is ABC a program and not a library?** It is written in C with global state,
  and a mapper of this project will replace it. The files between the two can be
  read and checked by hand.
- **Why is the logic cut out here, and not by ABC?** `module_to_aig` exports registers
  as latches, with the reset folded into the logic. That is right for a proof, but
  mapping it would turn each reset into gates.

- **Why store the cell function in the IR?** Without it, equivalence checking
  of the mapping depends on an external tool reading Liberty. With it, every
  mapping can be checked inside the project. This makes the "industrial"
  assurance story possible.
- **Why typed clock and reset pins?** A netlist where clocks are ordinary `i1`
  values forces clock-tree synthesis and timing analysis to guess clocks from
  connectivity. Keeping the `seq` types to the last layer preserves the
  information (AGENTS.md §8, §28).
- **Why is there no pin kind `tie`?** An earlier draft had one. The class says
  that a cell is a tie, and its function gives the value of each output, so the
  kind would only repeat it.
- **Why no canonicalization on cells?** At this level structure *is* the
  design. Merging two identical cells changes fanout, timing and placement.
