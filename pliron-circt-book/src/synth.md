# Synthesis: the synth dialect

Until now the design speaks of additions and comparisons on words. The `synth`
dialect speaks of single bits, and knows only **AND** and **NOT**. This is the
heart of logic synthesis.

## And-inverter graphs

As we saw, [AND and NOT are enough](bits-and-gates.md#algebra-for-circuits) to
build everything. A circuit drawn with only these two is an **and-inverter
graph**, or **AIG**:

- each **node** is an AND with two inputs;
- each **connection** may carry an inversion, drawn as a dot.

XOR takes three nodes:

<figure>
{{#include figures/xor.svg}}
<figcaption>An and-inverter graph of XOR. A dot at the input of a node inverts it.</figcaption>
</figure>

### Why reduce everything to one kind of gate?

It seems backward. The factory has hundreds of cells, and we use one. But the
purpose of this level is not to be the final circuit. It is to be **easy to
reason about**:

- With one kind of node there is one set of rules, not one for each pair of gate
  types.
- Two nodes with the same inputs and the same inversions are the same function.
  So they are found, with a simple table, and merged.
- A program can compare two AIGs, and *prove* that they are equal.
- The size (number of nodes) and depth (longest path) are fair estimates of area
  and delay, for *any* factory.

Kuehlmann and others used this structure for verification
[[Kue02]](bibliography.md#kue02), and Mishchenko, Chatterjee and Brayton showed
how to optimize it with many quick local improvements
[[Mis06]](bibliography.md#mis06). It is the basis of the program ABC
[[ABC]](bibliography.md#abc), which pliron-circt works with.

## One operation

The dialect has one operation, `synth.and_inv`. It takes any number of inputs,
each with a flag that says whether it is inverted, and gives their AND:

```text
%8 = synth.and_inv ~%5, ~%7        (not %5) and (not %7)
```

With a single input and the flag set, it is a NOT. Registers stay in `seq`: no
amount of AND and NOT makes a memory.

## Lowering the operations

| Operation | Becomes |
|---|---|
| `a & b` | `and_inv a, b` |
| `a \| b` | `~and_inv(~a, ~b)` |
| `a ^ b` | `and_inv ~(a & b), ~(~a & ~b)`: three nodes |
| `mux s ? t : f` | `~(~(s & t) & ~(~s & f))`: three nodes |
| `add`, `sub`, `mul`, ... | networks, shown in the [next chapter](arithmetic.md) |
| `icmp eq` | an XOR for each bit, then one wide AND |

## The counter as ANDs

After this stage the counter looks like this. (`~` marks an inverted input.)

```text
{{#include listings/3-synth.txt}}
```

Let us find the parts. **Lines `%1` to `%4`** take the word `count` apart into
its bits: call them c0, c1, c2, c3.

**Lines `%5` to `%14`** are the adder for `count + 1`. Adding 1 is much simpler
than a general addition:

```text
bit 0:  ~c0                             %14
bit 1:  c1 ^ c0                         %5, %7, %8
bit 2:  c2 ^ (c1 & c0)                  %6, %9, %10
bit 3:  c3 ^ (c2 & c1 & c0)             %11, %12, %13
```

Each bit flips exactly if *all the bits below it are 1*, as in the decimal
999 + 1. Nobody programmed this shortcut. The general adder was built with
the constant 1 as an input, and rules such as `a & 0 = 0` removed whatever a
constant input makes useless. Note how `%5`, which is c0 & c1, serves twice:
in the XOR of bit 1 and as the carry into bit 2.

**Lines `%15` to `%19`** are the mux. It still works on all four bits at once.

**Line `%24`** is `wrap`: enabled, and all four bits 1.

## The strict AIG

The last step makes every value one bit wide, and gives each node at most two
inputs. That is the **strict AIG**:

<details>
<summary>The counter as a strict AIG</summary>

```text
{{#include listings/4-strict-aig.txt}}
```

</details>

```text
{{#include listings/4-size.txt}}
```

You can check the 25 by hand. The adder has 9 nodes. The mux takes 3 for each of
4 bits, which is 12. `wrap` is an AND of five inputs, so 4. Together: 25. An
inversion costs nothing in this count, as it sits on a connection.

A wide AND can be split in different ways. As a chain, five inputs give a depth
of 4. As a tree, they give a depth of 3, with the same number of nodes. The pass
builds trees.

## The passes

| Pass | What it does |
|---|---|
| `remove_wires` | Removes the names |
| `lower_memories` | Turns memories into registers and muxes |
| `lower_comb` | Turns each word operation into `and_inv` |
| `canonicalize_and_inv` | Simplifies, and merges equal nodes |
| `lower_to_strict_aig` | Splits words into bits, and wide nodes into pairs |

**Canonical** means "in one agreed form". If `a & b` and `b & a` are always
written the same way round, equal things *look* equal and are easily merged.

## Leaving the building: AIGER

**AIGER** is a small file format for AIGs, used across research and industry
[[AIGER]](bibliography.md#aiger). pliron-circt can write and read it. The first
line of the counter's file is:

```text
{{#include listings/5-aiger-header.txt}}
```

The numbers are: 35 variables, of which 2 are inputs (`rst` and `en`; the clock
is implied), 4 are latches (AIGER's word for register bits), then 5 outputs
(four bits of `count`, and `wrap`), and 29 ANDs.

Why 29 and not 25? AIGER has no reset, so "if `rst`, then 0" must become logic:
one AND for each of the four bits.

## Check yourself

<details>
<summary>How many AND nodes does an 8-input AND need, and what is the smallest depth?</summary>

7 nodes (each one joins two things into one), with a depth of 3 as a tree.

</details>

<details>
<summary>Is a circuit with fewer AIG nodes always smaller on the chip?</summary>

Not always, but usually. The cells of a library do not match the nodes one to
one. The node count is an estimate that is good enough to steer by.

</details>

**Read more:** [[Mis06]](bibliography.md#mis06) is only four pages long.
[[HS]](bibliography.md#hs) and [[DM]](bibliography.md#dm) cover the theory of
logic optimization in depth.
