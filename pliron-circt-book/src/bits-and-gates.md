# Bits, gates and Boolean algebra

## One wire, two values

A wire on a chip has a voltage. Real voltages are messy: they drift, and they
pick up noise. Digital electronics makes a bargain. It calls every voltage
near the supply **1**, everything near zero **0**, and designs its circuits so
that the values in between never matter for long. What is left is the **bit**.

Several wires side by side make a **word**. Four wires carry four bits, which
can take 2 × 2 × 2 × 2 = 16 different values.

## Numbers from bits

Read a word as a number the way you read a decimal one, but with powers of two
instead of powers of ten:

```text
bit number     3   2   1   0
worth          8   4   2   1

    1011  =    8 + 0 + 2 + 1  = 11
```

Bit 0, on the right, is the **least significant bit**. In Verilog, `4'd11` and
`4'b1011` are both this value: four bits wide, written in decimal (`d`) or in
binary (`b`).

### A word has an end

Four bits can hold 0 to 15 and no more. If you add 1 to 15, the result needs a
fifth bit. If there are only four wires, that bit has nowhere to go:

```text
  1111      15
+ 0001       1
------
1 0000      the 1 on the left is lost, and 0000 = 0 is left
```

So hardware arithmetic goes round like a clock face. Mathematicians say it is
*modulo* 2<sup>N</sup> for a word of N bits.

### Negative numbers

There is no minus sign on a wire. Instead we agree that the leftmost bit is
worth *minus* its usual value. This is **two's complement**:

```text
worth         -8   4   2   1

    1011  =   -8 + 0 + 2 + 1  = -5
```

The pattern `1011` is therefore 11 *or* −5. **The wires do not know which.**
It depends only on how you choose to read them. The pleasant surprise is that
addition is the same circuit in both readings: 11 + 1 = 12 is `1100`, and
−5 + 1 = −4 is also `1100`. Comparison is different, though: is `1011` less
than `0001`? As −5, yes. As 11, no.

Remember this. It is the reason why pliron-circt's `comb` dialect has one
`add`, but two kinds of "less than".

## Gates

A **gate** computes a bit from bits. A **truth table** lists the output for
each combination of inputs. Here are the ones that matter:

| a | b | AND | OR | XOR | NAND | NOR |
|---|---|---|---|---|---|---|
| 0 | 0 | 0 | 0 | 0 | 1 | 1 |
| 0 | 1 | 0 | 1 | 1 | 1 | 0 |
| 1 | 0 | 0 | 1 | 1 | 1 | 0 |
| 1 | 1 | 1 | 1 | 0 | 0 | 0 |

And NOT, also called an **inverter**, has one input and gives the other value.

In words: AND is "both", OR is "at least one", XOR is "exactly one", and NAND
and NOR are the opposites of AND and OR.

## Algebra for circuits

In 1938 Claude Shannon showed that circuits of switches obey the algebra of
logic that George Boole had invented in the previous century
[[Sha38]](bibliography.md#sha38). This turned circuit design from craft into
calculation: you can change a formula with rules, and the circuit changes with
it.

Some rules, with `&` for AND, `|` for OR and `~` for NOT:

| Rule | Meaning |
|---|---|
| `a & 1 = a` | AND with 1 does nothing |
| `a & 0 = 0` | AND with 0 is always 0 |
| `a & a = a` | asking twice does not help |
| `a & ~a = 0` | nothing is both on and off |
| `~~a = a` | two inversions cancel |
| `~(a & b) = ~a \| ~b` | De Morgan's law |
| `a \| b = ~(~a & ~b)` | De Morgan's law, the other way round |

Look at the last one again. It says that **OR can be built from AND and NOT**.
So can XOR:

```text
a ^ b  =  ~(a & b) & ~(~a & ~b)
          not both     not neither
```

Every truth table, of any size, can be built from AND and NOT alone. This is
not a curiosity. It is the foundation of pliron-circt's [synthesis
stage](synth.md), which rewrites the whole design with exactly those two.

## Where transistors come in

In the usual technology, CMOS, a NAND gate takes four transistors and an AND
gate takes six, because it is a NAND followed by an inverter. This is why the
cells you will see at the end of the counter's journey are mostly NANDs, NORs
and stranger inverting gates: they are the cheap ones. Weste and Harris
[[WH]](bibliography.md#wh) explain how the transistors do it, and so does
[a later chapter](transistors.md#cmos-a-gate-from-two-switches) of this book.

## Check yourself

<details>
<summary>What number is <code>1111</code> as an unsigned word, and in two's complement?</summary>

15 (8 + 4 + 2 + 1) and −1 (−8 + 4 + 2 + 1).

</details>

<details>
<summary>Build NOT from a single NAND.</summary>

Connect both inputs to the same wire: `~(a & a) = ~a`. Since NAND also gives
you AND (a NAND and then a NOT), NAND alone is enough to build everything.

</details>

**Read more:** [[HH]](bibliography.md#hh) chapters 1 and 2;
[[PH]](bibliography.md#ph) appendix A.
