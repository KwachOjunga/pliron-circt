# `netlist` Dialect Specification (draft)

Status: **proposed**. Nothing in this document is implemented yet.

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

Multi-bit nets are not allowed. Every net is a bit, as in a Verilog
gate-level netlist. Buses exist only as port groupings, recorded as
`port_bus` attributes on the module for emission.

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
| `pins` | array of `{name, direction, kind}` | semantic | `direction ∈ {input, output, inout}`; `kind ∈ {data, clock, async_reset, async_set, scan_in, scan_enable, power, ground, tie}` |
| `class` | enum | semantic | `combinational`, `flop`, `latch`, `tie`, `buffer`, `clock_gate`, `macro`, `physical_only` (fill, tap, decap) |
| `area` | float | optimization (target-specific) | area from Liberty, in µm² |
| `dont_use` | bool | optimization | the mapper must not choose this cell |

**Regions.**
- `combinational` cells have one region whose block arguments are the input
  pins. It computes each output pin with `synth` and bit-routing ops and ends
  with a `netlist.yield` of the outputs, in pin order. This is the cell's
  **function**, derived from the Liberty `function` attribute.
- `flop` cells have a region giving `next_state`, plus attributes
  `clocked_on_edge ∈ {posedge, negedge}`, the `clear` / `preset` pin and its
  polarity, and the output-to-state relationship (`Q`, `QN`).
- `macro` cells have no function region. They are black boxes with pins (see
  "Black boxes").

**Verification.**
- Pin names are unique.
- The function region's arguments and yields match the input and output pins.
- `class = flop` requires exactly one `clock` pin.
- `class = combinational` requires that the function region contains no state.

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
| `placement` | optional `{x, y, orient, fixed}` | physical | a placement constraint, passed through to DEF |
| `origin` | location | debug | the source construct the cell came from |

**Verification.**
- `cell` resolves to a `cell_def` in a loaded library.
- The operand and result counts and kinds match the pins: a clock pin operand
  must be `!seq.clock`, an async reset pin `!seq.reset`, other pins `i1`.
- `instance` is unique in the enclosing module.
- The cell is not `dont_use` (an error after mapping, a warning before).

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

**Attributes.** `value: bool`; optionally `cell` (the tie cell to use).

**Verification.** In *fully mapped* form, every `netlist.tie` has a `cell`.

### `netlist.yield`

The terminator of `cell_def` function regions.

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
named by the library, plus constraints (SDC) that are generated from `seq`
clock information (see the GDSII work plan, task P-1). A `netlist` module plus
its library plus the SDC is a complete input for static timing analysis.

## Verification rules (summary)

| Level | Rule |
|---|---|
| Structural | every cell resolves; pins match; instance names are unique; nets are single-bit |
| Structural | one driver per net (guaranteed by SSA) |
| Semantic | no combinational loop through `combinational` cells (classified by `class`, not by name) |
| Semantic | clock pins are driven only by clock nets (from ports, clock buffers or clock gates) |
| Target legality | no `dont_use` cells; every tie mapped; every macro has a LEF (checked before handoff) |

## Canonical forms

1. **Partially mapped**: `netlist.cell` mixed with leftover `synth` ops. This is
   legal only between mapping passes.
2. **Fully mapped**: only `netlist.cell`, `netlist.tie` with a cell,
   `hw.instance` and ports. This is the handoff contract.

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

- **Gate-level Verilog netlist** (the handoff format). This contains *only*
  module headers, `wire` declarations and cell instances with named port
  connections (`.A(n1)`). There are no expressions, so the printer cannot
  introduce precedence or expression-blowup bugs (audit findings C3, H10).
  Every identifier is escaped (audit finding C9).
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
module xor2 (input a, input b, output y);
  wire n1, n2, n3;
  nand2_1 u1 (.A(a),  .B(b),  .Y(n1));
  nand2_1 u2 (.A(a),  .B(n1), .Y(n2));
  nand2_1 u3 (.A(b),  .B(n1), .Y(n3));
  nand2_1 u4 (.A(n2), .B(n3), .Y(y));
endmodule
```

## Known limitations

- Single-bit nets only. Buses are recovered at emission.
- No `inout` pins on internal cells in v1 (IO pads are macros).
- No power pins in the logical netlist. Power is connected by place-and-route
  (PDN). Power-aware flows (UPF) need explicit supply nets later.

## Design rationale

- **Why store the cell function in the IR?** Without it, equivalence checking
  of the mapping depends on an external tool reading Liberty. With it, every
  mapping can be checked inside the project. This makes the "industrial"
  assurance story possible.
- **Why typed clock and reset pins?** A netlist where clocks are ordinary `i1`
  values forces clock-tree synthesis and timing analysis to guess clocks from
  connectivity. Keeping the `seq` types to the last layer preserves the
  information (AGENTS.md §8, §28).
- **Why no canonicalization on cells?** At this level structure *is* the
  design. Merging two identical cells changes fanout, timing and placement.
