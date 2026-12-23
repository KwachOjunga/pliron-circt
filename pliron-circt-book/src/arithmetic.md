# How hardware does arithmetic

An addition can be built small, or it can be built fast. Choosing between them
is the clearest example of a decision that must be made while the compiler still
knows that something *is* an addition.

## The slow adder

The **ripple-carry adder** is a [chain of full adders](combinational.md#adding).
Consider the worst case, `1111 + 0001`:

```text
column 0:  1 + 1       = 0, carry 1
column 1:  1 + 0 + 1   = 0, carry 1      must wait for column 0
column 2:  1 + 0 + 1   = 0, carry 1      must wait for column 1
column 3:  1 + 0 + 1   = 0, carry 1      must wait for column 2
```

For 32 bits, the last column waits for 31 others. The size grows in step with
the width, and so does the delay.

## The fast adder

Can we know the carry into column 3 without waiting? Look at one column only, and
ask what it does with a carry:

- if a and b are both 1, it **generates** a carry whatever comes in:
  `g = a & b`;
- if exactly one is 1, it **propagates** a carry: one comes out if one comes in:
  `p = a ^ b`.

Now the good part. Two neighbouring groups of columns can be combined into one
larger group, which again has a `g` and a `p`:

```text
g = g_high | (p_high & g_low)       the high part makes a carry, or passes on
                                    the one that the low part made
p = p_high & p_low                  both parts pass it on
```

First combine single columns into pairs, then pairs into fours, then eights. Each
step *doubles* the reach. For 32 bits, five steps are enough, instead of 31.

This is the idea of the **Kogge-Stone adder**. Kogge and Stone published it in
1973, for a more general problem [[KS73]](bibliography.md#ks73). The price is
size: many groups are computed at every step.

## What it costs in practice

These numbers are measured on pliron-circt's five reference designs. "Smallest"
uses ripple-carry adders and simple multipliers. "Fastest" uses Kogge-Stone adders
and Wallace multipliers.

{{#include listings/sizes.md}}

R1 is the 8-bit counter, R2 a 16-bit calculator, R3 a queue, R4 a serial port and
R5 the [RISC-V datapath](processor.md).

Look at R5. The fast version has under 5% more nodes, but its longest path is a
third shorter. For R4 nothing changes at all: it has almost no arithmetic, so
the choice does not matter there.

These are the nodes *before* optimization. A tool such as ABC makes them
smaller.

## Multiplying

Multiplication by hand gives one row for each digit. In binary each row is
either 0 or a copy of the number, so making a row takes one AND per bit:

```text
        1011      11
      × 0101    ×  5
      ------
        1011      11 × 1
       0000       11 × 0, shifted once
      1011        11 × 1, shifted twice
     0000         11 × 0, shifted three times
     -------
     0110111      55
```

The work is in adding up the rows.

- The **array multiplier** adds them one after the other. It is simple and slow.
- The **Wallace tree** [[Wal64]](bibliography.md#wal64) uses a full adder in an
  unexpected way. A full adder turns *three* bits into *two* (sum and carry). So
  three rows become two, without waiting for any carry to ripple. Repeat until
  two rows are left, and add those with one fast adder. The number of rows falls
  by a third at each step, so even 32 rows need only 8 steps.

## Shifting

A shift by a variable amount is a **barrel shifter**. For an 8-bit word there are
three rows of muxes. The first shifts by 1 or not, the second by 2 or not, the
third by 4 or not. The three bits of the shift amount control the three rows.
Shifting by 5 is shifting by 1 and by 4.

## Dividing

Division is the expensive one. The **restoring** method is long division by hand:
try to subtract the divisor, and if the result would be negative, do not. Each bit
of the result needs a whole subtraction, and it must wait for the one before.
There is no equivalent of the Wallace tree.

For that reason, real designs rarely divide in a single cycle. They spread the
work over many cycles.

## Check yourself

<details>
<summary>How many doubling steps does a 64-bit Kogge-Stone adder need?</summary>

6, as 2<sup>6</sup> = 64. Twice the width costs only one step more.

</details>

<details>
<summary>Is the fast adder always the better choice?</summary>

No. Only the longest path limits the clock. An adder on a path that has time to
spare may as well be small.

</details>

**Read more:** [[HH]](bibliography.md#hh) chapter 5;
[[WH]](bibliography.md#wh) chapter 11, on datapath subsystems.
