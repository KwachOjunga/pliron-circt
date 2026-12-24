# RowHammer: harm by reading

In 2014, Yoongu Kim, Onur Mutlu and others reported something that should be impossible
[[Kim14]](bibliography.md#kim14). A program reads two addresses over and over. It writes
nothing. And in *other* places of the memory, which it never touched, bits change.

This breaks the first promise of every memory: a box keeps its content until somebody
writes to it. If you have read the last chapters, you can work out for yourself how it
happens. Let us do so.

## Set up the scene

What we know so far:

1. A 1 is a cell that lacks 69,000 electrons. [When 20,000 have come
   in](dram-cell.md#how-much-may-be-lost), it reads as 0.
2. Each cell is refreshed every [64 ms](dram-refresh.md#refresh). Between two refreshes,
   losses *add up*.
3. To read an address, its entire row is [opened](dram-system.md#four-commands). The
   word line goes from about 0 V to about 3 V, and back.
4. A word line is a wire. The next one is only some tens of nanometres away.

Point 4 is the crack in the wall. [Every wire is a capacitor with its
neighbours](electronics.md#three-parts), and all rows share one piece of silicon. *Two
rows are separate in the drawing, but not in the material.*

## How many electrons does it take?

How often can one open rows in a bank within 64 ms? A row cycle takes 46 ns:

```text
64 ms / 46 ns = 1.4 million times
```

So the victim next door does not see one disturbance, but up to 1.4 million of them
before anybody refreshes it. Now compare with what was measured:

| Year | Openings until the first bit flips | Time | Electrons for each opening |
|---|---:|---:|---:|
| 2014 [[Kim14]](bibliography.md#kim14) | 139,000 | 6 ms | 0.15 |
| 2020 [[Kim20]](bibliography.md#kim20) | 9,600 | 0.4 ms | 2 |

(The most vulnerable chips of each study. The electrons are our own estimate, 20,000
divided by the openings, with the same cell in both lines. The real cells differ.)

Look at the last column. **In a cell of 69,000 electrons, it is enough if each opening
of the neighbour lets two of them slip in.** In the older chip, one in seven times is
enough. No engineer would notice such a leak in a single access. It is less than a
hundredth of a percent of the charge. The danger lies in the repetition.

<figure>
{{#include figures/hammer.svg}}
<figcaption>The voltage of a cell that holds a 1, between two refreshes. Drawn by <code>memory.py</code>.</figcaption>
</figure>

So we need no exotic explanation. We only need *some* path by which one or two electrons
get across. There are several.

## Three paths

Here is a cut through the silicon, along the bit line. Two cells share one island, with
the contact to the bit line between them. The word lines are [buried in
trenches](dram-cell.md#building-a-bucket-in-no-space), and we look at their ends:

<figure>
{{#include figures/dram-section.svg}}
<figcaption>Two cells on one island of silicon. The word line of the neighbour has just been switched off, and has let go of its electrons.</figcaption>
</figure>

**Path 1: the neighbour's wire lifts my gate.** The voltage on one word line jumps by 3
V. Through the capacitance between the two, a small part arrives on the victim's word
line. Say 5%, which is 150 mV. Its transistor stays "off", but the current below the
threshold grows [tenfold for each 90 mV or so](transistors.md#the-60-millivolt-wall):

```text
10^(150 / 90) = 46 times more leakage, for as long as the neighbour is open
```

For a cell that just survives 64 ms, this makes 0.5 electrons for each opening. That is
the right size! But for an ordinary cell, which lasts 10 seconds, it is 0.003, and far
too little. So if this were the only path, the *leaky* cells should be the ones that
flip. Kim and others tested exactly that, and found no strong relation. **There must be
another path.** That is how a small calculation helps to judge an explanation.

**Path 2: the neighbour lets electrons loose.** An open word line attracts electrons.
They gather around it by the thousand, since that is [how a transistor
conducts](transistors.md#the-field-effect-transistor). Some are caught in defects at the
surface, called **traps**. When the word line is switched off, they are set free, in the
middle of the island. But some drift to the victim, which is a *positive* spot and
attracts them. Simulations of the cell name this as the main path when rows are opened
and closed quickly. Luo and others give a short summary of these studies
[[Luo25]](bibliography.md#luo25).

Note what does the harm here: not that the row is open, but that it is **switched**. Kim
and others had concluded the same from their measurements: the toggling of the word line
is the cause.

**Path 3: the passing word line.** On the other side of the victim runs a word line that
belongs to other islands. It passes at a small distance through the insulator. While it
is on, its field pulls at the electrons near the victim. This acts *while the row is
open*, and so grows with the time.

Is that the full story? No. Models based on these paths predict that hammering from both
sides should turn only 1 into 0. In real chips, Luo and others see both directions, and
in the weakest cells 0 to 1 comes *first* [[Luo25]](bibliography.md#luo25). The outline
is clear, but the details are still being studied.

## Why now, and not in 1975?

Interference between cells is as old as DRAM itself. Manufacturers tested for it from
the start. Three things changed together as cells shrank:

| Shrinking makes | and so |
|---|---|
| the bucket smaller | fewer electrons are needed for a flip |
| the distance smaller | more electrons get across |
| more cells, with more spread | the worst cell is further out |

All three push in the same direction. That is why the number of openings fell from
139,000 to 9,600 within six years. Disturbance also reaches further. In the newest chips
of the 2020 study, flips were seen up to six rows away.

## From the physics to an attack

A cache would hide the problem, since most reads never reach the DRAM. So the program
throws its data out of the cache each time:

```text
repeat:
    read X             X and Y lie in two rows of the same bank
    read Y             so each read closes the other's row
    flush X, flush Y   out of the cache, so that the next read goes to the DRAM
```

Every part has a reason that you know. *Two* rows of *one* bank are needed, because a
row that stays open is not switched. If X and Y lie on *both* sides of the victim, it
gets twice the dose. This is **double-sided** hammering, the most effective form. And
because [neighbours in silicon](dram-system.md#which-address-goes-where) need not be
neighbours in the address, attackers first have to find out the map.

One wrong bit is a crash, perhaps. Is it also a *danger*? In 2015, Seaborn and Dullien
of Google showed how [[Sea15]](bibliography.md#sea15). The operating system keeps **page
tables** in the same DRAM. They say which piece of memory belongs to which program. Fill
the memory with such tables, hammer, and wait until a flip changes one of them so that
it points to another table. Now the program can write its own permissions. An ordinary
program has become master of the machine, *by reading*.

The separation between programs is built on the promise that memory keeps its content. A
fault of a few electrons goes through all layers above it. This is a lesson that reaches
beyond DRAM: **each layer trusts the one below, and nobody checks the trust.**

## Defences, and what each one costs

Try to find them yourself first. There are only a few places to begin.

**Refresh more often.** The victim must be refreshed before the critical count is
reached. For 139,000 openings that is every 6 ms, and takes 45% of the time. For 9,600
openings, it is every 0.4 ms, and would take 650% of the time. It cannot be done.

**Correct the errors.** The study of 2014 found words with two, three and four wrong
bits. [SECDED](dram-refresh.md#repairing-error-correcting-codes) corrects one. It was
made for rare and independent faults, and an attacker makes them neither.

**Roll dice.** Each time a row is closed, refresh one of its two neighbours with a small
probability p. This is **PARA**, from the same paper. It needs no memory at all. The
chance that a victim is *never* refreshed during N openings is (1 − p/2)ᴺ:

| p | N = 139,000 | N = 9,600 |
|---|---:|---:|
| 0.1% | 10⁻³⁰ | 0.8% |
| 0.72% | 0 for all purposes | 10⁻¹⁵ |

Beautiful for the old chips. For the new ones, p must grow, and so does the cost. And
one must know which rows *are* neighbours, which only the maker knows.

**Count.** Keep a counter for each row that is opened often, and refresh its neighbours
in time. Exact counters for all rows are expensive. So the makers of DDR4 chips built in
something smaller, called **TRR**, and did not say how it worked. Frigo and others found
out. It follows only a few rows at a time. Hammer *many* rows at once, and it loses
track. On 13 of 42 modules that were thought safe, bits flipped again
[[Fri20]](bibliography.md#fri20). In April 2024, the standard for DDR5 added a counter
in *every row* (**PRAC**). When it runs high, the chip can ask the controller for a
pause [[Can24]](bibliography.md#can24).

**Build better cells**, with more distance or fewer traps. This costs area, in a product
that is sold by the bit.

## RowPress: do not press either

Our third path has a consequence. If an *open* row disturbs too, one should be able to
do harm by opening it seldom, but for long. Luo and others tested it in 2023. Keep the
row open for 7.8 µs instead of some 36 ns, and on average 18 times fewer openings are
enough. In the extreme case, with a row that stays open for 30 ms, *one* single opening
flips bits [[Luo23]](bibliography.md#luo23).

Moreover, these are almost entirely *different cells*. So it is a second mechanism, and
a defence that only counts openings misses it. A controller that keeps rows open to be
fast helps the attacker.

## What to take along

Trace the chain once more. Each link was in one of the last chapters:

```text
memory must be cheap    ->  one small bucket for each bit
small bucket            ->  few electrons, and few to spare
sold by the bit         ->  rows packed as close as possible
word lines are shared   ->  every read switches an entire row
refresh is costly       ->  64 ms in which small losses add up
------------------------------------------------------------------
a neighbour that is switched often enough destroys the bit
```

No link is a mistake. Each is the sensible answer to a cost. **RowHammer is not a bug in
a design. It is what remains when every reserve has been spent.** Whoever builds
hardware should ask where else this is true.

It also concerns the chapters ahead. [Computing with DRAM](processing-in-dram.md) means
opening rows, again and again, and several at once.

## Check yourself

<details>
<summary>Why does reading <em>one</em> address in a loop, with a flush each time, hardly hammer when the controller keeps rows open?</summary>

The row stays in the amplifiers. All later reads are row hits, and the word line is not
switched. A second row in the same bank forces it to close and open. (But see RowPress:
the open row does harm in its own way.)

</details>

<details>
<summary>Would a memory made of SRAM suffer from RowHammer?</summary>

Not in this way. The ring pushes every small disturbance back at once, so nothing adds
up between two accesses. DRAM has nobody who pushes back until the next refresh.

</details>

<details>
<summary>A chip flips after 2,000 openings. How large must p be in PARA for a chance of 10⁻¹⁵?</summary>

(1 − p/2)²⁰⁰⁰ = 10⁻¹⁵ needs p/2 = 34.5 / 2000, so p = 3.5%. One in every 29 openings
causes an extra one.

</details>

<details>
<summary>Why can the operating system not simply watch for programs that hammer?</summary>

It sees neither single memory accesses nor the map from addresses to rows. The processor
counts cache misses, but many honest programs have many of these.

</details>

**Read more:** [[Kim14]](bibliography.md#kim14), which is easy to read after this
chapter; [[Mut20]](bibliography.md#mut20), a survey of the first years;
[[MutC]](bibliography.md#mutc), the lectures on memory robustness.
