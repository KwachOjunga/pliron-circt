# Combinational logic

A circuit is **combinational** if its outputs depend only on its inputs *right
now*. It has no memory. Give it the same inputs tomorrow and you get the same
outputs. In the language of mathematics, it is a function:

```text
O = F(I)
```

## Choosing: the multiplexer

The most useful small circuit is the **multiplexer**, or *mux*. It has two data
inputs and a select input, and passes on one of the two:

```text
y = sel ? t : f          if sel is 1, y is t; otherwise y is f
```

With gates: `y = (sel & t) | (~sel & f)`.

This is how hardware does "if". And here is the first big difference from
software. A program that runs `if` does *one* of the two branches. **A circuit
computes both, always, and the mux throws one result away.** Both branches
exist as electronics. There is no way not to build one of them.

## Adding

To add by hand, you work from right to left and carry. Hardware can do the
same. For each column there are three bits to add: one from each number, and
the carry from the right. The circuit for one column is the **full adder**:

| a | b | carry in | carry out | sum |
|---|---|---|---|---|
| 0 | 0 | 0 | 0 | 0 |
| 0 | 0 | 1 | 0 | 1 |
| 0 | 1 | 0 | 0 | 1 |
| 0 | 1 | 1 | 1 | 0 |
| 1 | 0 | 0 | 0 | 1 |
| 1 | 0 | 1 | 1 | 0 |
| 1 | 1 | 0 | 1 | 0 |
| 1 | 1 | 1 | 1 | 1 |

Read the last two columns together as a two-bit number: it is simply how many
of the three inputs are 1. As formulas:

```text
sum       = a ^ b ^ carry_in
carry_out = (a & b) | (carry_in & (a ^ b))
```

Put four of them side by side, connect each carry to the next column, and you
have a 4-bit adder. It is called a **ripple-carry** adder, because in the worst
case a carry ripples through every column. The chapter on
[arithmetic](arithmetic.md) shows a faster one.

## Comparing

- **Equal:** `a == b` when every pair of bits agrees. That is an XOR for each
  pair (which is 1 if they differ), and then a check that all of them are 0.
- **Less than:** subtract, and look at whether you had to borrow at the end.
  So a comparison costs about as much as an adder.

## Shifting

Shifting left by a *fixed* number of places costs **nothing at all**. No gate
is needed: bit 0 of the input is just wired to bit 1 of the output, and so on.
Shifting by a *variable* number of places needs a row of muxes for each bit of
the shift amount: shift by 1 or not, then by 2 or not, then by 4 or not.

## Nothing is instant

A gate takes a short time to respond, somewhere around tens of picoseconds. (A
picosecond is a millionth of a millionth of a second.) A signal that passes
through ten gates in a row takes about ten times as long as through one.

The longest path from any input to any output is the **critical path**. It
decides how fast the circuit can be used. While signals are still travelling,
the outputs can flicker through wrong values. They are only right once
everything has settled.

Hence two measures of a piece of logic, which often pull against each other:

- **area**, or how many gates there are;
- **depth**, or how many gates lie one behind another on the longest path.

## Loops are forbidden

What if the output of a combinational circuit is connected back to its own
input? `y = ~y` has no solution: if `y` is 0 it must be 1, and the other way
round. A real circuit would oscillate or settle at random. pliron-circt
therefore rejects every design with a **combinational cycle**. A loop is fine
only if it passes through a register, which is the subject of the next chapter.

## Check yourself

<details>
<summary>A software programmer writes <code>if (rare) y = a * b; else y = a;</code> to avoid a costly multiplication. Does this save anything in combinational hardware?</summary>

Not in area: the multiplier must exist, since it might be needed. It computes
all the time, and the mux ignores it. (Designers have other ways to save the
*energy*, such as holding the multiplier's inputs still.)

</details>

<details>
<summary>What does <code>x &lt;&lt; 3</code> cost, if the 3 is constant?</summary>

Nothing. It is only wiring.

</details>

**Read more:** [[HH]](bibliography.md#hh) chapter 2 for combinational design
and timing, and chapter 5 for adders, comparators and shifters.
