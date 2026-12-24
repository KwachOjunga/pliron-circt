# `synth` Dialect Specification

Status: **partly implemented**, in `src/synth/` (feature `synth`).

| Part | Status |
|---|---|
| `synth.and_inv`, its verifier and evaluator | implemented (`ops.rs`) |
| Canonicalization | implemented (`canonicalize_and_inv`) |
| Form checks | implemented (`check_form`, `is_synth_form`, `is_bit_blasted`, `is_strict_aig`) |
| Lowering of `comb` | implemented (`lower_comb`, `lower_comb_bitwise`, `remove_wires`) |
| Memories | implemented as registers (`lower_memories`); a stub for macros (`lower_memory_to_macro`) |
| Bit-blasting and the strict AIG | implemented (`bit_blast`, `split_and_inv`, `lower_to_strict_aig`) |
| AIGER | implemented (`Aig`, `module_to_aig`, `aig_to_module`) |
| `synth.maj_inv`, `synth.choice` | not yet (phase 2) |

The rest of this document is the contract that the remaining parts must meet.

Related documents:
- [netlist_dialect.md](netlist_dialect.md): the layer below `synth`.
- [plans/gdsii_flow_workplan.md](plans/gdsii_flow_workplan.md): when this
  dialect is built.
- [plans/technology_mapping_workplan.md](plans/technology_mapping_workplan.md):
  how `synth` is mapped to cells.

---

## Overview

`synth` is a **technology-independent, bit-level Boolean network**. It is the
form a design takes after word-level RTL (`comb`) has been decomposed into
Boolean logic and before it is mapped onto library cells (`netlist`).

The core of the dialect is an **And-Inverter Graph (AIG)**: every
combinational function is built from 2-input AND nodes with optional inversion
on each input. An AIG is the standard subject graph for logic optimization and
technology mapping. Every function can be expressed as one, its structure is
uniform, and it maps directly to the AIGER exchange format used by ABC,
model checkers and equivalence checkers.

```text
Verilog ─► sv ─► hw/comb/seq ─► synth ─► netlist ─► OpenROAD ─► GDSII
                                 ▲
                           this document
```

## Design goals

1. **Exact Boolean semantics.** Every `synth` value has exactly one 2-state
   meaning at every point in time, so equivalence with the source is decidable
   with SAT.
2. **A uniform subject graph.** Optimization (balancing, rewriting, refactoring)
   and mapping (cut enumeration, Boolean matching) operate on one node kind.
3. **State stays explicit.** Registers stay `seq` operations, with clock,
   reset and polarity intact. They are not turned into feedback loops, so
   clock-tree synthesis, timing analysis and register mapping can still see
   them.
4. **Lossless interchange.** A `synth` module can be written to AIGER and read
   back with no change in meaning, so external tools (ABC, `eqy`,
   model checkers) can serve as oracles.
5. **Preserving architectural choices without encoding them as behaviour.** Which
   adder architecture was chosen is an implementation fact (AGENTS.md §29). It is
   recorded as an optimization attribute, never as part of the semantics.

## Non-goals

- **4-state logic.** X and Z are resolved at the `sv` → core boundary (see
  "Relationship to 4-state logic"). `synth` is strictly 2-state.
- **Tri-states, multiple drivers, `inout`.** These are handled before `synth`
  (rejected or converted to muxes) or after it (pad cells in `netlist`).
- **Timing and area.** `synth` has no delays and no cell costs. Those belong
  to the library and to `netlist`.
- **Word-level arithmetic.** Add, multiply and compare are lowered *into*
  `synth`. They are not `synth` operations.
- **Latches.** v1 rejects level-sensitive state. A later version may add
  `synth.latch` with its own contract.

## Abstraction level

> A `synth` operation means *a Boolean function of its operands, evaluated in
> zero time within one clock cycle*, at the abstraction level of a
> technology-independent gate network.

It does **not** mean a gate, a cell, a wire with physical identity, or a delay.
Two `synth.and_inv` nodes computing the same function of the same operands
are interchangeable. Structural hashing is legal.

## Semantic model

A `synth`-form `hw.module` is a **synchronous transition system**:

```text
S(t+1) = F(S(t), I(t))      F is the AIG cone feeding each register's input
O(t)   = G(S(t), I(t))      G is the AIG cone feeding each output
```

where:
- `I(t)` are the module's data inputs at cycle `t`;
- `S(t)` are the values of the `seq.compreg` / `seq.firreg` results;
- every edge in `F` and `G` is a `synth.and_inv` node, a bit-routing op, a
  constant, an input or a register output.

Clocks and resets are **not** inputs to `F` or `G`. They are resources that
decide *when* `S` advances (see "Timing model").

### Multi-bit values

`synth.and_inv` is defined on `iN` and works **bitwise**: bit `k` of the result
depends only on bit `k` of each operand. This keeps the IR compact for wide
datapaths. The *bit-blasted normal form* (see "Canonical forms") restricts
every node to `i1`, and mapping and AIGER export require that form.

## Type system

`synth` defines no new types. It uses:

| Type | Role in `synth` | Hardware meaning |
|---|---|---|
| builtin signless `iN`, N ≥ 1 | data values | instantaneous 2-state bit vector |
| `!seq.clock` | register clock operand only | clock resource; never data |
| `!seq.reset` | register reset operand only | reset resource; never data |

**Type-classification rule.** A `synth` operation's operands and results
must be data types. An op that accepts or produces `!seq.clock`, `!seq.reset`
or `!seq.mem` is a verifier error. This is the rule that closes audit finding
H8 at this layer.

## Operations

### `synth.and_inv`

**Purpose.** An N-input AND whose inputs can each be inverted. It is the only
logic node in the AIG.

**Semantics.**
```text
result = (inv_0 ? ~x_0 : x_0) & (inv_1 ? ~x_1 : x_1) & ... & (inv_{n-1} ? ~x_{n-1} : x_{n-1})
```
applied bitwise. With one operand it is a buffer (`inv_0 = false`) or an
inverter (`inv_0 = true`). There is no separate NOT node.

**Operands.** `x_0 … x_{n-1}`, n ≥ 1, all of the same type `iN`.

**Results.** One `iN` value of the same type.

**Attributes.**

| Name | Type | Default | Category | Constraint |
|---|---|---|---|---|
| `inverted` | array of `bool`, one per operand | none (required) | **semantic** | length == number of operands |

**State / timing.** None. The node is pure, zero-latency and can be evaluated
speculatively.

**Verification.**
- n ≥ 1.
- All operands and the result have the same signless integer type of width ≥ 1.
- `inverted.len() == n`.
- No operand is a resource type.

**Canonicalization** (each rule preserves the Boolean function):
- Sort operands by the position of their definition in the block, moving the
  inversion flags with them. A constant operand comes last.
- `and(x, x) → x`; `and(x, ~x) → 0`.
- `and(x, 1) → x`; `and(x, 0) → 0` (constants are `hw.constant`). Several
  constant operands are combined into one, which is not inverted.
- `and_inv(and_inv(a, b), c)` with no inversion on the inner node may be
  flattened to `and_inv(a, b, c)` *when the inner node has one use*. This
  makes nodes wider than two operands, so the caller chooses it
  (`Flatten::Yes`). `Flatten::No` keeps a strict AIG strict.
- An operand that is itself a single-operand node is read through:
  `and_inv(~and_inv(~x), y)` becomes `and_inv(x, y)`. Inversions therefore sit
  on edges, and a double inversion folds to `x`.
- Structural hashing: two nodes with the same sorted (operand, flag) list are
  merged.
- A node with no uses is erased.

The rules are applied to a whole block until nothing changes. A block with a
combinational cycle is an error. Constants that become unused are left for
dead-code elimination.

**Lowering.**
- *Down:* bit-blasted into `i1` nodes of at most two operands for mapping and
  AIGER export.
- *Out:* one AIGER AND gate per 2-input `i1` node. A buffer or inverter becomes a
  literal, not a gate.

**Example.**
```text
%n0 = synth.and_inv %a, %b {inverted = [false, true]} : i1   // a & ~b
%n1 = synth.and_inv %n0 {inverted = [true]} : i1             // ~(a & ~b)
```

**Non-example.**
```text
%bad = synth.and_inv %clk, %en {inverted = [false, false]} : !seq.clock
// error: synth.and_inv operands must be data types; clock gating is
//        seq.clock_gate, not Boolean logic.
```

### `synth.maj_inv` (optional, phase 2)

**Purpose.** A 3-input majority node with inversion flags, for
Majority-Inverter Graph (MIG) optimization of arithmetic-heavy logic.

**Semantics.** `result = maj(x_0', x_1', x_2')`, where `x_i' = inv_i ? ~x_i : x_i`
and `maj(a,b,c) = (a&b)|(a&c)|(b&c)`.

**Verification.** Exactly 3 operands, otherwise the same rules as `and_inv`.

**Lowering.** Expand to AIG (`maj = (a&b) | (c&(a|b))`, written with ANDs and
inversions), or map directly to a library majority or full-adder carry cell.

### `synth.choice` (optional, phase 2)

**Purpose.** Record several structurally different but functionally
equivalent implementations of one signal, so the mapper can choose between
them ("structural choices"; ABC `dch`).

**Semantics.** All operands **must** be functionally equivalent. The result
equals any of them. This is a *proof obligation on the pass that creates the
node*, not something the verifier can check.

**Verification.** Two or more operands of the same data type. Optionally (debug
builds), a SAT check that the operands are equivalent.

**Lowering.** The mapper selects one operand. Any pass that is not
choice-aware must collapse the node to operand 0 before running.

### Reused operations

These operations are legal inside a `synth`-form module, with unchanged
semantics:

| Op | Why it is allowed |
|---|---|
| `hw.constant` | Boolean constants 0 and 1 (and wide constants before bit-blasting). |
| `comb.concat`, `comb.extract`, `comb.replicate` | Pure bit routing; they produce no logic. |
| `seq.compreg`, `seq.firreg` | State boundaries (see "State model"). |
| `seq.from_reset`, `seq.to_reset` | The same net as an `i1` and as a reset; they produce no logic. |
| `hw.instance` | Hierarchy, when it has not been flattened. |
| `hw.output`, block arguments | Module interface. |

Every other operation is **illegal** in `synth` form and must be lowered
first (see "Lowering"). This includes `hw.wire`, which the Verilog import
creates for every named variable, and `seq.clock_gate`.

## State model

`synth` keeps the `seq` register operations unchanged. In `synth` form:
- the register's data input must be driven by the `synth` cone `F`;
- the reset *value* must be a constant (`hw.constant`). A register whose
  reset value is not constant stays in `seq` form and is rejected when it
  reaches mapping (see audit finding M5).

**Synchronous resets.** `lower_sync_resets` replaces each `seq.firreg` with a
synchronous reset by a `seq.compreg` whose input is
`active ? reset_value : input`. Most libraries, such as `sky130_fd_sc_hd`, have no
flop with a synchronous reset, so this logic exists on the chip anyway. Doing it
before technology mapping lets the mapper merge it with what is around it. It is a
pass of its own, and not a part of `lower_comb`, because a target whose flops have
such a pin wants to keep the reset. After the usual cleanup it costs one AND for each
bit. Asynchronous resets are not touched: they act without a clock edge, which no
logic in front of the register can do.

Memories (`seq.hlmem*`) are **not** allowed in `synth` form. They must first be
lowered to one of these:
1. **flops** (`lower_memories`): one `seq.compreg` for each word, plus a write
   decoder and read multiplexers. The logic is built out of `comb` ops, which
   `lower_comb` then lowers, so that adding a memory needs no second set of
   lowerings. Word 3 of a memory named `m` gets the name `m_3`; or
2. **macros** (`lower_memory_to_macro`): an `hw.instance` of an external SRAM
   module, kept as a black box through `synth` and mapped to a `netlist` macro
   cell. Only the interface exists so far.

As flops, with `sel_p(a) = enable_p & (address_p == a)` for write port `p`:

```text
next(a)   = sel_n(a) ? data_n : ... sel_1(a) ? data_1 : word(a)
word(a)  := next(a)                       at the write clock
data_r   := word(address_r)               read-first,  at the read clock
data_r   := next(address_r)               write-first, at the read clock
```

| Left open by `seq.hlmem` | Chosen |
|---|---|
| `read_during_write = undefined` | `read-first`, which needs no extra logic |
| `write_conflict = undefined` | `last-wins` |
| An out-of-bounds read | some word of the memory: high address bits are ignored |

An out-of-bounds write matches no word, because the whole address is compared.
The following are errors, and leave the memory as it was:
- write ports on different clocks, because a register has one clock;
- `write-first` with a read port on another clock than the writes, because the
  IR does not say which edges coincide;
- more than 65536 words (`MAX_REGISTER_WORDS`).

A macro promises to behave as the memory it replaces. Its module name holds
everything that decides the behaviour, for example
`seq_mem_16x8_a4_1r1w_read_first_last_wins`: 16 words of 8 bits, a 4-bit
address, one read and one write port, and both policies. Two different
memories can therefore never share a declaration by accident. Choosing a real
macro whose behaviour matches is left to technology mapping.

## Timing model

`synth` has **no** intra-cycle timing. Its timing model is entirely the
`seq` one: a register samples its `synth` cone at the active edge of its
`!seq.clock`. There are three consequences:
- Retiming (moving registers across `synth` logic) is a *sequential*
  transformation. It must preserve the reset state and the observable I/O
  sequence, and may not be done by a combinational rewrite.
- Delay-aware decisions (balancing for depth, mapping for delay) use the
  logic **depth** as a proxy, until `netlist` adds library timing.
- Clock-domain identity is inherited from `seq` (audit finding M4). A `synth`
  cone that reads registers from two clock domains feeding a register in a
  third is legal in `synth`, but it must be flagged by CDC analysis.

## Combinational cycles

A cycle in the `synth` graph that contains no `seq` register is **illegal**.
The `hw.module` verifier already rejects such cycles (`src/hw/cycles.rs`).
Ops are classified through `StateBoundaryInterface`, not by name, so `synth`
ops are covered automatically: they are combinational, and only `seq`
registers break a path.

## Relationship to 4-state logic

Verilog is 4-state and `synth` is 2-state. The `sv` → core import owns the
conversion, and it must follow a documented policy. The recommended policy for
synthesis:

| Source construct | Meaning at import |
|---|---|
| `x` / `z` in a constant | don't-care. The import picks 0 and records an `x_assumed` debug attribute. |
| `casez` / `casex` wildcards | expanded to explicit bit masks; no X propagation. |
| `===`, `!==` | rejected in synthesizable code. |
| a read of an undriven net | error (no implicit X). |

An optimization that is valid in `synth` (for example `and(x, 0) → 0`) may be
invalid under 4-state *simulation* semantics. Running it is legal only because
`synth` is 2-state by definition. Gate-level simulation of the final netlist
must therefore be compared with RTL simulation **in 2-state mode**, or with
X-pessimism disabled.

## Verification rules (summary)

| Level | Rule |
|---|---|
| Structural | operand count, width equality, `inverted` length |
| Structural | no resource types on `synth` ops |
| Semantic (module) | no combinational cycles in `synth` form |
| Semantic (module) | only the allowed ops are present (the `synth`-form legality check) |
| Target legality | bit-blasted, at most 2-input normal form (checked by the mapper and AIGER export, not the generic verifier) |

## Canonical forms

1. **`synth` form**: only allowed ops. `and_inv` may be multi-bit and n-ary.
2. **Bit-blasted form**: `synth` form, and every `and_inv` is on `i1`.
   `comb.concat` / `extract` appear only at module, register and instance
   boundaries: an `extract` reads a port, a register or an instance result,
   and a `concat` feeds only those. There is no `comb.replicate`.
3. **Strict AIG form**: bit-blasted form, and every `and_inv` has one or two
   operands. This is the input contract for mapping and AIGER export.

Each form is a property checked by a function (`is_synth_form`, and so on).
`check_form` gives the reason a module is not in a form.
Passes declare which form they require and which they produce.

### From `synth` form to a strict AIG

`lower_to_strict_aig` runs these passes in order:

| Pass | Requires | Establishes |
|---|---|---|
| `bit_blast` | `synth` form | bit-blasted form |
| `canonicalize_and_inv` with `Flatten::Yes` | | each AND as wide as it can be, so that the next pass is free to choose its tree |
| `split_and_inv` | | at most two operands for each node |
| `canonicalize_and_inv` with `Flatten::No` | | no duplicate nodes, no constant operands |

Unused routing ops and constants are then erased.

- **Bits.** Node bit `k` reads bit `k` of each operand. Routing ops and
  constants are followed to the bit they select, so a constant that reaches a
  node through a `concat` is propagated too. Ports, registers and instances
  keep their words: one `extract` takes each bit that is used, and one `concat`
  makes each word that one of them is given.
- **Trees.** `split_and_inv` combines the two operands with the fewest nodes
  before them first. This gives the least depth for that node, and a late
  operand is used near the root. The tree shapes are the only choice made
  here; balancing across nodes is left to later optimization.
- **Idempotence.** Each pass leaves a block that already has its result
  unchanged. `lower_to_strict_aig` only canonicalizes a strict AIG, so trees
  that another pass chose are kept.
- **What is lost:** which nodes came from one word. Locations and attributes are
  copied to every bit.

The order of ops in the block does not matter, because an `hw.module` body is
a graph. Constants are not propagated through registers, since that is a
sequential optimization that depends on the reset state.

## Lowering

### Into `synth`, from `comb`

| `comb` op | `synth` structure | Notes |
|---|---|---|
| `and` / `or` / `xor` | one n-ary `and_inv`; `or` via De Morgan; `xor` as `~(a & b) & ~(~a & ~b)`, 3 nodes per bit | An n-ary `xor` is a balanced tree of these |
| `not` | single-operand inverting `and_inv` | |
| `mux` | `~(c & ~t) & ~(~c & ~f)` per bit | `c` is replicated to the width |
| `add` / `sub` | adder network on `i1` nodes; `a - b` is `a + ~b + 1` | The architecture is a **pass option** (`LowerOptions::adder`): ripple-carry or Kogge-Stone. It is not recorded in the IR, because canonicalization merges nodes of different cones. |
| `neg` | `~x + 1`, with the same adder | |
| `mul` | array, or a Wallace tree of full adders | The architecture is a pass option (`LowerOptions::multiplier`). Large multipliers may instead stay word-level and map to a `netlist` macro. |
| `divu` / `divs` / `modu` / `mods` | restoring array | **Refinement:** `comb` leaves division by zero undefined, and the lowering fixes it to all-ones, for the quotient and the remainder. This is legal: it refines undefined to defined. Signed ops divide the magnitudes and then set the sign. |
| `shl` / `shru` / `shrs` | log-depth barrel shifter: one mux row for each amount bit worth less than the width | Any higher amount bit gives 0 (or the sign). |
| `icmp` | `eq`: one n-ary node over the XNORs; orders: the borrow of a subtraction | Signed predicates invert both sign bits first. |
| `any` / `all` / `parity` | `all` and `any` are one n-ary node over the bits; `parity` is a balanced `xor` tree | Splitting n-ary nodes into balanced trees is left to `split_and_inv`, so that one place chooses tree shapes |
| `concat` / `extract` / `replicate` | kept as they are (routing) | |

**What is preserved:** the Boolean function of every output and register
input, every register (clock, reset, polarity, reset value), the hierarchy
that was not flattened, port names and order, and source locations as `loc`.

`hw.wire` is not in the table because it has no logic. `remove_wires` replaces
each wire by its source and moves the name to that value if it has none. So a
register keeps the name of its variable, and names of intermediate values are
lost.

**What is discarded on purpose:** word-level structure and operator identity
(`add` versus a hand-built adder).

**Required analyses:** none. The lowering is local per op.

**Preconditions:**
- the module verifies;
- no 4-state constructs remain;
- no latches;
- every memory is already lowered to flops or a macro instance.

### Out of `synth`

- **To `netlist`:** technology mapping. See
  [plans/technology_mapping_workplan.md](plans/technology_mapping_workplan.md).
- **To AIGER** (interchange): strict AIG form; registers become AIGER latches,
  and the reset logic is folded into the next-state function. *This loses reset
  style* (sync versus async), which is why AIGER is used only for equivalence
  checking and as an oracle for external tools. It is never the main path to
  `netlist`. See "AIGER" below.

### AIGER

`Aig` is a graph as plain data, which `Aig::write` and `Aig::read` convert to and
from the binary format. `module_to_aig` and `aig_to_module` convert it to and
from a module.

```text
hw.module (strict AIG) ──module_to_aig──► Aig ──write──► file ──► ABC, Yosys
                       ◄──aig_to_module──     ◄──read───
```

| Module | AIGER |
|---|---|
| bit `k` of a port or register `a` | an input, output or latch named `a[k]`, or `a` if it is the only bit |
| `and_inv` with two operands | an AND |
| `and_inv` with one operand | an inversion on the edges that leave it |
| `seq.compreg` | latches |
| `seq.firreg` | latches, where the next state is the reset value while the reset is active |
| `seq.from_reset`, `seq.to_reset` | nothing: both ends are the same literal |
| the clock | implicit, so its port is not an input |

**What is preserved:** the function of every output and next state, the order and
names of ports and registers, and the graph itself: each AND is one node, and a
round trip through a file and a module gives the same graph.

**What is lost:** the reset style, clock names, source locations, and the
difference between a reset port and an `i1`. A module that is read back has a
`seq.compreg` for each register, on a port `clock`. Characters of a name that an
identifier cannot have become `_`.

**What is an error, because AIGER cannot express it:** an instance (flatten it
first), a clock output, and registers on two clocks. Taking two clock domains for
one could prove something false.

**Initial values.** A register in the IR has none (decision D4 in
[frontend_subset.md](frontend_subset.md)), so its latch starts *unknown*. With
`InitialState::Reset`, a register with a reset starts at its reset value instead,
for a check that begins after the reset. In the other direction, a latch that
starts at 0 or 1 is an error, because the IR cannot say so.

**Unsupported parts of the format:** the ASCII variant, and the bad states,
constraints, justice properties and fairness constraints of version 1.9.

**For checks against other tools:**
- ABC's `cec` matches registers *by name*, and compares their next states. A
  register without a name, such as a word of a memory, is matched only if both
  files have the same order.
- Yosys writes the clock as an input, and reorders latches.
  `formalff -clk2ff; delete -port w:clock` removes the clock. A latch that is
  also an output gets both names, in either order, with a space between them.

## Formal semantics and equivalence

- `synth` form maps exactly to a Boolean transition system, so combinational
  equivalence is a SAT problem and sequential equivalence is a model-checking
  problem.
- The required proof at each boundary:
  - core → `synth`: combinational equivalence of every output and next state
    (**gate G2**, below);
  - `synth` → `synth` (every optimization pass): `cec` in CI on the benchmark set.

### Gate G2

G2 (`tools/irsim/tests/g2.rs`) proves the strict AIG of R1–R5 equal to the source
RTL, which Yosys reads independently of `v-parser`. ABC does the proof.

Registers are not paired, because they need not correspond: the importer
gives a registered memory read its own registers, so R3 has 159 register bits
where the source has 150. Instead, a function `h` gives the state of the source
for each state `s` of ours, and for every `s` and input `i`:

```text
out_source(h(s), i)  = out_ours(s, i)
next_source(h(s), i) = h(next_ours(s, i))
```

By induction, every run of ours has the outputs of some run of the source. `h` is
found by name, from the `hw.wire` that the importer makes for each variable. A
wrong `h` can only make the proof fail.

| Not in the AIGER files | How the gate treats it |
|---|---|
| `x` in the source | Yosys takes 0. The source allows this, so a proof is valid. A correct lowering that chose another value would fail |
| Asynchronous resets | treated as synchronous on both sides; the sets of registers that have one must be equal |
| Clocks | Yosys must find only rising edges, and the export allows a single clock |

The proof covers both ends of `LowerOptions`: the smallest networks and the
fastest. The gate must also detect planted bugs in each design.

## Cuts

A *cut* of a node is a few variables, the leaves, that every path from the inputs to the node goes through. The
node is then a function of the leaves, and a cell with that function can replace everything between.

```text
a ──┐
    AND ─ x ──┐            cuts of y:  {x, c}     x & c
b ──┘         AND ─ y                  {a, b, c}  (a & b) & c
c ────────────┘                        {y}        itself
```

`CutSets::new(view, limits, rank)` finds cuts of up to 6 leaves for every node of an `AigView`:

1. A cut of an AND is made of one cut of each operand. Its truth table comes from theirs, without a look at the
   nodes between.
2. A cut that has all the leaves of another one is dropped.
3. `rank` orders the others, and only the first `CutLimits::cuts` stay (*priority cuts*). So time and space for
   each node have a limit, and both are linear in the size of the graph.

- **The caller ranks**, because what is best depends on the mapper: arrival time, or area. `rank` is called for a
  node after its operands, so it can use what was decided for them. `deepest_first` needs no library.
- **With a limit, a good cut can be missed**, also one that a dropped cut of an operand would have led to.
- **For cells, `CutLimits::redundant` keeps the cuts that step 2 drops.** One more leaf can make the cell smaller, if
  that leaf is there anyway. See [The cover](netlist_dialect.md#the-cover).
- **The function may not depend on every leaf**, as the graph can contain redundant logic. Use
  `TruthTable::without_unused` before looking for a cell.
- **A register is a border:** its output is an input of the graph, and its next value a root.

The unit tests compare the cuts of small random graphs with those found by trying every set of variables.
`tools/irsim/tests/cuts.rs` checks the functions and the time on the EPFL and ISCAS'85 circuits.

## Examples

**Minimal: a 1-bit full adder in strict AIG form**
```text
// sum = a ^ b ^ cin, cout = maj(a, b, cin); let p = a ^ b
%t0 = synth.and_inv %a, %b {inverted = [false, true]} : i1    // a & ~b
%t1 = synth.and_inv %a, %b {inverted = [true, false]} : i1    // ~a & b
%xn = synth.and_inv %t0, %t1 {inverted = [true, true]} : i1   // ~p (xnor)
%t2 = synth.and_inv %xn, %cin {inverted = [true, true]} : i1  // p & ~cin
%t3 = synth.and_inv %xn, %cin {inverted = [false, false]} : i1 // ~p & cin
%ns = synth.and_inv %t2, %t3 {inverted = [true, true]} : i1   // ~sum
%c0 = synth.and_inv %a, %b {inverted = [false, false]} : i1   // a & b
%c1 = synth.and_inv %xn, %cin {inverted = [true, false]} : i1 // p & cin
%nc = synth.and_inv %c0, %c1 {inverted = [true, true]} : i1   // ~cout
// sum and cout are the complemented literals of %ns and %nc: an AIG keeps
// inversions on edges, so consumers read them with inverted = true.
```

**Interaction: a registered output stays in `seq`**
```text
%n  = synth.and_inv %a, %b {inverted = [false, false]} : i1
%q  = seq.firreg %clk, %n, %rst, %zero {is_async_reset = false, reset_polarity = "active_high"} : i1
```

**Invalid: word-level arithmetic left over**
```text
%s = comb.add %a, %b : i8     // error in synth form: comb.add must be lowered
```

## Known limitations

- No latches, tri-states or multi-driver nets.
- Optimization passes must preserve `seq` register identity. Retiming is out of
  scope for v1.
- The adder and multiplier architecture is fixed per pass run, not chosen per
  cone with timing information (that needs `netlist` timing).

## Design rationale

- **Why an AIG and not a richer gate set?** A uniform node makes cut
  enumeration and Boolean matching straightforward, and it is the format every
  external oracle (ABC, model checkers) speaks. Richer gates (XOR, MUX) are
  recovered during mapping, where the library defines what is cheap.
- **Why keep `seq` registers instead of AIGER-style latches?** AIGER latches
  have no clock or reset identity. Mapping must choose between sync- and
  async-reset flops, enable flops and scan flops, and clock-tree synthesis must
  know clock pins. Erasing that information here could not be undone (AGENTS.md
  §41.15).
- **Why multi-bit `and_inv` at all?** Wide bitwise logic (bus masking, muxing)
  would otherwise expand early into thousands of nodes, which makes
  intermediate IR huge and hard to read. Bit-blasting is deferred until a pass
  needs it.

## Future work

`synth.latch`; `maj_inv` and `choice` (phase 2); XOR-AND graphs for
cryptographic datapaths; retiming as a `seq`+`synth` pass; don't-care-based
optimization with explicit `synth.dont_care` annotations.
