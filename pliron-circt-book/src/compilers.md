# Compilers, IR and pliron

## What a compiler does

A compiler translates from one language to another in three parts:

- the **front end** reads the source and works out what it means;
- the **middle** improves the program and rewrites it into simpler forms;
- the **back end** writes the result.

Between them the program lives in an **intermediate representation**, or
**IR**. It is a data structure in memory, made for programs to work on rather
than for people to write.

A good IR is not a copy of the source text. Verilog has a dozen ways to describe
a register. In the IR there is one, so a pass that works on registers needs to
know only one.

## Operations and values

The IR here is a list of **operations**. Each takes some **values** and makes
new ones:

```text
%0: i4 = add count, 4'd1
%1: i4 = mux en ? %0 : count
```

- `%0` is a value. It has a **type**, `i4`, which is a 4-bit word.
- `add` is the operation. `count` and the constant `4'd1` are its
  **operands**.

Each value is made in exactly one place and never changes. This property is
**static single assignment**, or **SSA**, and most modern compilers use it. (The
classic paper is by Cytron and others [[Cyt91]](bibliography.md#cyt91).) It
makes questions simple to answer. Where does `%0` come from? There is only one
place it can.

For hardware, SSA has a lovely side effect: **a value is a wire**. The operation
that makes it is what drives the wire, and the operations that use it are what
the wire is connected to. The IR *is* the circuit diagram.

But SSA does not say everything about hardware. It says nothing about clocks,
registers or time. Those need operations of their own with carefully written
meanings.

### Order without meaning

In a program, a value must be computed before it is used. In a circuit,
everything runs at once, and loops through registers are normal: the counter's
next value depends on the present one, which is the register's output. So the
body of a hardware module is a **graph region**: the order of the lines has no
meaning, and a line may use a value that is made further down.

## Dialects

One giant set of operations for everything, from modules to factory cells, would
be impossible to keep straight. So the IR is divided into **dialects**. A
dialect is a family of operations, types and rules for one level of detail:

| Dialect | What it talks about | A typical operation |
|---|---|---|
| `hw` | structure: modules, ports, instances | `hw.module` |
| `comb` | logic on words, without time | `comb.add` |
| `seq` | registers, memories and clocks | `seq.firreg` |
| `synth` | logic from ANDs and NOTs | `synth.and_inv` |
| `netlist` | cells of a real library | `netlist.cell` |
| `sv` | writing SystemVerilog text | `sv.assign` |

One design can use several at once. A module fresh from the importer has `hw`
for its frame, `seq` for its registers and `comb` for the logic between them.

## MLIR, CIRCT and pliron

This way of building compilers comes from **MLIR**, a framework that lets
projects define their own dialects and share the machinery
[[MLIR]](bibliography.md#mlir). **CIRCT** is a project that uses MLIR for
hardware [[CIRCT]](bibliography.md#circt).

MLIR and CIRCT are written in C++. **pliron** is a framework with the same ideas,
written in Rust [[Pli]](bibliography.md#pli). **pliron-circt** follows CIRCT's
division into dialects, on top of pliron. That is where the name comes from.
It does not copy CIRCT blindly. Each operation has its own written meaning in
the project's documentation.

## Verifiers

Every operation has a **verifier**: code that checks that it makes sense. An
`add` of a 4-bit and an 8-bit value is refused. So is a register whose clock
input is an ordinary bit of data.

The verifiers are run again and again as the design is transformed. If a pass has
a bug and builds nonsense, the verifier often catches it right there, rather than
three stages later. This leads to the project's design rule: *make illegal states
difficult to represent*.

A verifier has limits. It can tell that a circuit is **well formed**. It cannot
tell that it is **the circuit you wanted**. Part III is about that harder
question.

## Passes

A **pass** goes over the IR and changes it. Some passes improve the design (two
equal gates become one). Others lower it (an `add` becomes gates). Compiling is a
sequence of passes, and each has the same duty: *the meaning must stay the same*.

## Check yourself

<details>
<summary>Why is a dialect for AND gates not enough on its own, as everything ends up as gates anyway?</summary>

Information is lost on the way down. As gates, an addition can no longer easily
be recognized, tested against the source, or given a different adder. Each level
exists for the work that is easiest to do there.

</details>

**Read more:** [[MLIR]](bibliography.md#mlir) is quite readable for a research
paper, and explains the reasoning behind dialects.
