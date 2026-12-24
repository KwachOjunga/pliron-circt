# What does "better" mean?

Synthesis searches among circuits that compute the same function for the *best* one. The
[last part](choosing.md#what-the-substrate-tells-synthesis) showed that "best" depends
on the material. This part shows that it depends on the machine as well. First we need
the two levers that a synthesis tool has: the **primitive** it thinks in, and the
**cost** it minimizes.

## Three stages

Every logic synthesis flow has the same skeleton:

1. **Restructure**, with an abstract primitive and a simple cost: the number of nodes,
   and the depth. The library is not known yet.
2. **Map**: cover the graph with real cells, at real costs.
3. **Repair**, with real wires: resize, buffer, copy, move.

The first stage has the most freedom and the least knowledge, and the last has it the
other way round. That is why the choice of primitive matters. It decides what stage 1
can *see*.

## Lever 1: the primitive

We know the [AIG](synth.md#and-inverter-graphs), with ANDs and free inversions. Two
relatives have the same form:

| Graph | Node | Sees well | Suits |
|---|---|---|---|
| AIG | AND | control logic | CMOS, and proofs |
| XAG | AND, XOR | adders, checksums, cryptography | LUTs, quantum circuits, encrypted computing |
| MIG | majority of three | carries | adders in CMOS, [AQFP, spin](new-switches.md#the-common-thread), [memory arrays](logic-in-memory.md) |

Compare them on the **full adder**, the most common circuit of all:

```text
sum   = a ^ b ^ c
carry = maj(a, b, c)
```

- As an XAG: `carry = ((a ^ b) & (a ^ c)) ^ a`. Together with the sum: **one AND** and
  four XORs.
- As an MIG: the carry is *one node*, and the sum takes two more: `sum = maj(~carry,
  maj(a, b, ~c), c)`. **Three nodes** in all.
- As an AIG: seven nodes at best.

(The script `examples/numbers.py` checks these for all eight inputs.)

### Majority has its own algebra

Amarù, Gaillardon and De Micheli showed that majority and inversion can do everything
AND and OR can, and that a small set of rules is enough to turn any such graph into any
equal one [[AGM16]](bibliography.md#agm16). Three of the rules:

```text
maj(x, x, y)  = x                                    two of three decide
maj(x, ~x, y) = y                                    a draw: the third decides
maj(x, u, maj(y, u, z)) = maj(z, u, maj(y, u, x))    x and z may change places
```

The third one is powerful. If x arrives late, it can be moved up from the inner node to
the outer one, and the longest path gets shorter by a node. With `u = 0` it is the
familiar rule that ANDs can be regrouped. With `u` a real signal, *no such rule exists
for ANDs*. That is why the carry chain of an adder, which is `c' = maj(a, b, c)` again
and again, can be shortened by this algebra. An AIG tool finds a fast adder only by
luck.

In their experiments, a commercial-style flow with an MIG stage in front gave 13% less
delay on average. This is a gain in ordinary CMOS, simply from looking through other
glasses.

## Lever 2: the cost

### Delay: logical effort

Counting nodes is a poor estimate of delay. A better one can still be done by hand
[[SSH]](bibliography.md#ssh). The delay of a gate, in units of a small inverter's, is

```text
delay = g × h + p
```

- **h**, the electrical effort: the load it drives, divided by its own input load. This
  is the fanout, more or less.
- **g**, the logical effort: how much worse this gate is than an inverter at driving,
  because of transistors in series. It is 1 for an inverter, 4/3 for a NAND2 and 5/3 for
  a NOR2, if holes are half as fast as electrons.
- **p**: the gate's own burden.

Now derive the best number of stages for driving a large load. Say the load is 64 times
the input of the first gate. One inverter: 64 + 1 = 65 units. Three, each driving 4
times its own size: 3 × (4 + 1) = 15. Six, each driving twice: 6 × (2 + 1) = 18. **The
best is a factor of about 4 for each stage**, whatever the technology's speed. So a tool
measures delay in "FO4", the delay of an inverter with a fanout of 4, and good results
in one process stay good in the next.

And notice where the material hides: g comes from the ratio of holes to electrons. With
equal carriers, NAND2 and NOR2 both have 3/2.

### Energy

From [C × V² × activity](electronics.md#why-a-gate-takes-energy), activity is what logic
can influence. Take an AND of four random inputs. Each input is 1 half of the time. The
probability that a node is 1 is 1/4 after the first gate, 1/8 after the second and 1/16
after the third, in a chain. A node toggles with probability 2 × p × (1 − p): 0.375,
0.219, 0.117. In a tree the two first gates both have 0.375, and the last 0.117. So here
**the chain uses less energy, and the tree is faster**. Put the busiest inputs last, so
that fewer nodes see them.

There is a catch: in the chain, inputs arrive at different times, and gates may switch
back and forth before they settle. Such **glitches** can use a fifth or more of the
power in arithmetic, and only a simulation with delays shows them.

### Everything else

Area, leakage, the length of wires, testability, the number of clocked gates, the number
of writes to a memory cell that wears out. Costs can be combined, usually as: *meet the
clock, then minimize area and power*. That is a constraint and a goal, and not a sum.

## Don't-cares: the free lunch

A cost says what you want. A **don't-care** says what you may do. If some combination of
inputs can never happen, or if a result is not looked at, the tool can choose the output
freely. Consider a digit from 0 to 9 in four bits. "Is it 8 or 9?" is, strictly, `d3 &
~d2 & ~d1`. As 10 to 15 never occur, `d3` alone does.

The information is easy to see at a high level ("this is a decimal digit") and very hard
to rediscover from ANDs. Here is the recurring lesson of this book: [use information
before lowering loses it](big-picture.md#why-so-many-steps).

## Where pliron-circt stands

It uses an AIG and offers two ready-made costs: a [small or a fast adder and
multiplier](arithmetic.md). The rest is done by ABC.

> **Not built yet.** Majority and XOR nodes, don't-cares and power are not in the
> `synth` dialect. The dialect is a natural place for the first two.

## Check yourself

<details>
<summary>Drive a load of 256 units from an input of 1. How many stages of inverters, and what delay?</summary>

256 = 4⁴, so four stages. The delay is 4 × (4 + 1) = 20. One stage would take 257.

</details>

<details>
<summary>Verify <code>maj(x, ~x, y) = y</code>.</summary>

One of x and ~x is 1 and the other is 0. The majority is then decided by y.

</details>

**Read more:** [[SSH]](bibliography.md#ssh); [[AGM16]](bibliography.md#agm16);
[[Tes19]](bibliography.md#tes19); [[DM]](bibliography.md#dm) on don't-cares.
