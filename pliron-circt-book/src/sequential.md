# Memory, clocks and resets

Combinational logic cannot count. To know that the next number is 6, a circuit
must *remember* that it is at 5. This chapter adds memory, and with it, time.

## The register

The basic memory element is the **flip-flop**. It has a data input `d`, an
output `q` and a **clock** input. Its whole behaviour is one sentence:

> At the moment the clock goes from 0 to 1, `q` takes the value of `d`. At all
> other times, `q` keeps its value.

That moment is the **rising edge**. A **register** is a group of flip-flops
that share a clock and hold one word.

A flip-flop is like a camera. The scene (`d`) moves all the time. The
photograph (`q`) changes only when the shutter clicks.

## The clock

The **clock** is a signal that goes 0, 1, 0, 1 at a steady rate. All registers
of a simple design listen to the same clock, so they all take their photograph
at the same moment. The time between two rising edges is one **cycle**.

This is the idea that makes large chips possible. Between two edges, the
combinational logic may flicker as it likes. Nobody is looking. It only has to
be right *by the next edge*.

<figure>
{{#include figures/loop.svg}}
<figcaption>Every synchronous circuit has this shape.</figcaption>
</figure>

With `S` for the stored state, `I` for the inputs and `O` for the outputs, in
cycle number `t`:

```text
S(t+1) = F(S(t), I(t))        the next state
O(t)   = G(S(t), I(t))        the outputs
```

These two lines are the most important in the book. They are the meaning that
pliron-circt gives to a design, and all its [correctness checks](simulation.md)
are statements about them. `F` and `G` are ordinary combinational logic. *All*
the memory is in `S`.

## How fast can it go?

A signal leaves a register, passes through logic, and must arrive at the next
register a little before the next edge. That "little before" is the **setup
time** of the flip-flop:

```text
clock period  ≥  time to leave the register
               + longest path through the logic
               + setup time
```

Suppose these are 0.3 ns, 4.5 ns and 0.2 ns. (The numbers are invented.) The
period must be at least 5 ns, so the clock can run at 200 million cycles per
second, or 200 MHz. To go faster, shorten the longest path.

There is also a **hold time**: `d` must stay still for a moment *after* the
edge. If a path is *too short*, new data can arrive so early that it spoils the
photograph. A slower clock does not help with that one.

Two different words are easy to confuse here. **Delay** is physical time, in
nanoseconds. **Latency** is a number of cycles. A result that arrives "two
cycles later" has a latency of 2 at any clock speed.

## Starting up: reset

When a chip is switched on, each flip-flop wakes up as 0 or 1 at random. A
**reset** signal puts the registers into a known state. There are several kinds,
and mixing them up is a real source of broken chips:

- **Synchronous:** reset is looked at only at the clock edge, like any other
  input.
- **Asynchronous:** reset acts at once, without waiting for the clock.
- **Active-high** or **active-low:** whether 1 or 0 means "reset now". The
  names of active-low signals often end in `_n`.

### Priority

Our counter has both a reset and an enable. What if both are 1? Two answers:

```text
reset wins                          enable wins
----------                          -----------
if reset:        state := 0         if enable:
else if enable:  state := next          if reset:  state := 0
                                        else:      state := next
```

On the right, a reset is *ignored* while enable is 0. The two look alike and
are different circuits. pliron-circt never leaves this open: in its register
operation, reset always has priority, and anything else must be written out as
ordinary logic.

## Watching the counter

Here is our 4-bit counter for the first few cycles, computed by pliron-circt's
own simulator. It resets in the first cycle, and is paused (`en` = 0) in the
fourth.

<figure>
{{#include figures/wave.svg}}
<figcaption>Each dashed line is a rising edge. The question mark is the unknown value before the first reset takes effect.</figcaption>
</figure>

Notice that `count` changes only at the edges. Notice also that the pause in the
fourth cycle shows its effect *afterwards*: in the fifth cycle the count is
still 2.

## Memories

A register file or a RAM is a large set of words of which you use only one or
two at a time, chosen by an **address**. That raises a question that registers
do not have. If you read a word in the same cycle in which you write it, do you
get the old value or the new one?

- **read-first**: the old one;
- **write-first**: the new one;
- **undefined**: whatever the hardware finds easiest, so you must not rely on
  it.

A compiler that guesses here is a compiler that breaks designs. pliron-circt
makes you say it. See [the seq dialect](seq.md). How a memory works inside, and
why the question arises, is the subject of [a part of its
own](memory-arrays.md).

## Check yourself

<details>
<summary>The longest path of a design gets twice as long. What happens to its latency in cycles, and to its highest clock speed?</summary>

The latency in cycles does not change. The highest clock speed drops to a
little more than half (a little more, since the register's own times did not
double).

</details>

<details>
<summary>Why is a loop through a register allowed, when a loop through gates is not?</summary>

The register breaks the loop in time. `count := count + 1` is not an equation
that must hold at one moment. It says that the *next* count is the *present* one
plus 1.

</details>

**Read more:** [[HH]](bibliography.md#hh) chapter 3 on sequential design and
timing; [[PH]](bibliography.md#ph) appendix A.
