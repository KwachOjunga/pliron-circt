# Type classes: data, clock, reset, storage, reference

Status: implemented (`src/type_class.rs`). Closes audit findings H5, H8 and the
muxing part of H12.

## Problem

Every SSA value in these dialects has a type, but types mean different
*kinds* of things in hardware (AGENTS.md §5, "value vs signal vs storage"):

- an `i8` is a value that combinational logic can compute with;
- a `!seq.clock` is a timing resource that decides when state changes;
- a `!seq.mem` is a handle to storage with identity;
- an `!hw.inout` is a reference to a bidirectional net.

Before this change, any op that was generic over types accepted all of them.
`hw.bitcast` turned a clock into an `i1` and back, a union carried a clock in
and read it out as data, `comb.mux` selected between two memories, and
`seq.compreg` registered a clock. Each of these verified, but none of them has
a hardware meaning.

## The classes

| Class | Meaning | Types |
|---|---|---|
| **Data** | A value with a fixed bit width that combinational logic may compute with, reinterpret or store in a register. | `iN` (builtin, signless or not), `!hw.int<N>`, `!hw.enum<..>`, and `!hw.array`, `!hw.struct`, `!hw.union` and `!hw.typealias` whose elements are all data |
| **Clock** | A clock net. It decides when state changes and is not a Boolean. | `!seq.clock` |
| **Reset** | A reset net, interpreted by the consuming op's reset policy. | `!seq.reset` |
| **Storage** | A handle to a storage resource with identity. | `!seq.mem<..>` |
| **Reference** | A reference to a net, as opposed to its value. | `!hw.inout<..>` |

An aggregate takes the class of its elements. If they are all data it is
data. Otherwise it takes the class of its first element that is not data, so a
struct that holds a clock is not data.

A type that does not implement the interface (for example `!hw.module_type`
or a type from another dialect) has **no** class. Every rule below treats
"no class" as "not data". An unknown type is rejected, never silently
accepted (the root cause of H8 was treating an unknown width as "skip the
check").

## Rules

| Op | Rule |
|---|---|
| `hw.bitcast`, `hw.slice`, `hw.concat` | Operands and results are data, and both widths must be known. They reinterpret bits, which only data has. |
| `hw.constant` | The result is an integer type (`iN` or `!hw.int<N>`) of the attribute's width. |
| `hw.array_*`, `hw.struct_*`, `hw.union_*` | Every operand and result is data. This stops a clock or memory from entering or leaving an aggregate. |
| `comb.mux` | Both branches and the result are data. Selecting a clock is clock muxing, which needs a glitch-free primitive (future `seq.clock_mux`), and selecting a memory has no meaning. |
| `hw.wire` | The input is data, a clock or a reset. Naming a clock or reset net is legitimate and changes nothing about its type. Storage and references are rejected, because a wire carrying a memory handle has no hardware meaning. |
| `seq.compreg`, `seq.firreg` | The registered value is data. Registering a clock or a memory handle has no meaning. |
| `seq.hlmem` | The element type is data. |

All other `comb` ops already require signless integers. The `sv` dialect is an
emission dialect, and its clock and reset checks remain in `validate_module`.

## Not covered here

- **Clock identity and domains** (audit M4). All clocks still share one type.
  This note only separates clocks from data.
- **Where memory handles come from** (rest of H12). A `!seq.mem` can still be
  a module port or reach `hw.output`. Requiring `seq.hlmem_read` and
  `seq.hlmem_write` to take their memory directly from `seq.hlmem` belongs with
  the `seq` contract work (issue `seq-contract`).
- **Type verifiers** (audit M1). An aggregate type that contains a clock can
  still be *named*, for example as a port type. Ops just cannot create,
  read or reinterpret it.

## Using it

```rust
use crate::type_class::{TypeClass, class_of, is_data};

if !is_data(ctx, ty) { /* reject */ }
match class_of(ctx, ty) { Some(TypeClass::Clock) => .., _ => .. }
```

New types implement `TypeClassInterface` with `#[type_interface_impl]`. The
`synth` dialect's "data types only" rule is a single `is_data` check.
