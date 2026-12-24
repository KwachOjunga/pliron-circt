# FPGAs: hardware you can rewrite

A chip takes months and millions to make. An **FPGA**, *field-programmable gate array*,
is a finished chip that becomes *your* circuit when you load a file into it. It takes
seconds, and can be repeated.

## A gate that can be any gate

How do you build a gate whose function is decided later? Write down the truth table and
look it up. A function of 4 inputs has 16 rows. Store 16 bits in memory cells, and let
the inputs select one through a mux. That is a **look-up table**, or **LUT**.

```text
inputs a b c d  --->  [ 16 stored bits, 16-to-1 mux ]  --->  output
```

Today's LUTs have 6 inputs, 64 bits, and can often be split into two smaller ones.
Around them are flip-flops, a fast carry chain, blocks of memory, multipliers, and above
all **wires with programmable switches**. The wires take most of the area and most of
the delay.

## The price

Kuon and Rose measured the gap to a standard-cell chip in the same 90 nm process
[[KR07]](bibliography.md#kr07), for circuits of logic only:

| | FPGA compared with standard cells |
|---|---:|
| Area | 35 times |
| Delay | 3 to 4 times |
| Switching power | 14 times |

Memory blocks and hard multipliers reduce the gap in area to about 18, and more use of
them could bring it below 5. In return, there are no masks to pay for and no months to
wait. FPGAs win for small numbers, for things that must change, and for testing a chip
before it is made.

## Mapping to LUTs

Here is the most beautiful difference to standard cells. **A LUT does not care which
function it holds.** An XOR of six inputs costs the same as an AND of six. What counts
is only *how many inputs* a piece of logic has.

So the question of mapping changes. For cells it was: "which patterns of the library
match here?" Now it is: "**where can I cut the graph so that at most 6 wires cross?**"

A **cut** of a node is a set of signals that together determine it. Take `y = ((a & b) ^
c) & (a | d)`. There are 4 nodes in this drawing, and one cut of y is `{a, b, c, d}`.
Four signals: one LUT does all.

The method:

1. Go through the graph from the inputs. For each node, build its cuts from the cuts of
   its two inputs, and keep those of at most 6 signals.
2. For each cut, the depth is one more than the largest depth among its signals. Keep
   the best.
3. Go backwards from the outputs, and take the chosen cuts.

In 1994 Cong and Ding proved that the **smallest possible depth** for a given graph can
be found this way in polynomial time, by a flow argument [[CD94]](bibliography.md#cd94).
For the smallest *area*, the problem is hard, and tools use good guesses. Keep "for a
given graph" in mind. A different graph of the same function may map better, so
restructuring before still matters.

The same enumeration of cuts is now used for standard cells: list cuts, compute the
function of each, and look it up in a table of the library's functions. ABC does this
for [our counter](netlist.md#technology-mapping).

### What is good for LUTs?

- Depth in ANDs is not depth in LUTs. A 6-input LUT can absorb some five levels of ANDs,
  or only one.
- XOR is free inside a LUT. So [XAGs](cost.md#lever-1-the-primitive) fit well.
- **Do not touch the adders.** A carry chain goes through special wires, ten times
  faster than LUTs. A tool must recognize an adder and leave it whole. If `a + b` has
  been lowered to ANDs, that chance is gone. For an FPGA, pliron-circt would have to
  stop [`comb.add`](comb.md) earlier than it does now.
- Kogge-Stone is a *bad* choice here. It avoids the fast carry chain and uses more of
  the slow wires. **The best adder for a chip is the worst one for an FPGA.**

## A substrate for ideas

An FPGA is itself a "material", with its own natural gate, its costs and its forbidden
patterns. If you have read [Part VII](choosing.md#what-the-substrate-tells-synthesis),
nothing here is new in kind.

The LUT is also a small *memory used as logic*. Turn the sentence round, and you are
close to the last chapters of this part.

> **Not built yet.** pliron-circt has no FPGA target.

## Check yourself

<details>
<summary>How many 6-input LUTs does an AND of 36 inputs need, and in how many levels?</summary>

Six for the inputs and one to join them: 7 LUTs, 2 levels.

</details>

<details>
<summary>How many functions can a 6-input LUT hold?</summary>

2<sup>64</sup>, one for each way to fill 64 bits. That is why no one matches LUTs by
pattern.

</details>

**Read more:** [[CD94]](bibliography.md#cd94); [[KR07]](bibliography.md#kr07).
