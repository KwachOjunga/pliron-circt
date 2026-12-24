# Accelerators: no instructions at all

If the job is always the same, no instruction needs to be fetched. The program becomes
the wiring. This is an **accelerator**. In the best cases it is a hundred or a thousand
times more efficient than a processor, and it can do nothing else.

## Where the gain comes from

Dally, Turakhia and Han list the sources [[Dal20]](bibliography.md#dal20). Each one
removes a line from [the energy table](cpu.md#where-the-energy-goes):

1. **Special operations.** One unit does in a cycle what takes a processor tens of
   instructions.
2. **Special number formats.** Use 5 bits if 5 bits are enough.
3. **Many units in parallel.**
4. **Local memory.** Small, close, and with exactly the right width.
5. **No overhead** of instructions.

They also stress the condition: usually *the algorithm must change* to make the most of
the hardware. An accelerator for a bad algorithm loses to a processor with a good one.
And the part that is not accelerated limits everything. If 90% of the work becomes
infinitely fast, the whole is only ten times faster (**Amdahl's law**).

## The systolic array

The most important example. Matrix multiplication is the core of neural networks, and
consists of `sum = sum + w × x`, thousands of millions of times.

The multiplier is cheap. The trouble is that each step wants three numbers from memory,
and a read costs far more than the arithmetic. Kung's idea, from 1982
[[Kun82]](bibliography.md#kun82): **when a number has been fetched, use it many times
before letting it go.** Let it wander through a row of units, like blood pumped through
a body. Hence the name.

<figure>
{{#include figures/systolic.svg}}
<figcaption>A systolic array. The weights w stay in place. Each cell talks only to its neighbours. The inputs of lower rows start later, so that each meets its sum.</figcaption>
</figure>

Count for an array of n × n: in each cycle there are n² multiplications, but only about
2n numbers cross the edge. For n = 256, that is 65,536 multiplications and 512 numbers.
So every number that enters does the work of 128.

And look at it as a physical designer: each wire goes only to the neighbour. There is no
long wire, and no net with a large fanout. The clock does not depend on n. *It is a
circuit that already knows what a chip looks like.*

Google's first Tensor Processing Unit has this very array: 256 × 256 multipliers of 8
bits, with a peak of 92 million million operations per second. On its users' workloads
it was 15 to 30 times faster than a contemporary CPU or GPU
[[Jou17]](bibliography.md#jou17).

### The choice of what stays

In the picture, the weights stay and inputs and sums move. One could also keep the sums
in place, or the inputs. Which is best depends on the shape of the matrices, and on
which numbers can be used again. This choice is called the **dataflow**. Eyeriss, a
well-known research chip, chose one that keeps rows of a picture in place, and measured
what each level of its memory costs [[Che17]](bibliography.md#che17).

Multiplying by zero is wasted work, and many weights are zero. Skipping them saves
energy, but breaks the regular pattern. Then units run idle, and logic is needed to find
the next non-zero. Below roughly half zeros, it often does not pay.

## From an algorithm to a circuit

Who writes the Verilog? For a regular accelerator, a program can. **High-level
synthesis**, HLS, starts from a loop in C or a similar language
[[Con11]](bibliography.md#con11), and has to decide three things that the C program does
not say:

- **Scheduling:** in which cycle does each operation happen?
- **Allocation:** how many units of each kind are there?
- **Binding:** which operation runs on which unit, and which value sits in which
  register?

Take `y = a*b + c*d`. With two multipliers: both in cycle 1, the sum in cycle 2. With
one multiplier: cycles 1 and 2, with a mux at its inputs and a register for the first
product, and the sum in cycle 3. *Same function, half the area, more time.*

This is a level above everything in Part II. There, the Verilog fixed each register and
each cycle, and the compiler had to [respect them](seq.md). An HLS tool *chooses* them.
So it needs an IR in which time is not yet fixed. CIRCT [[CIRCT]](bibliography.md#circt)
has such dialects for pipelines, for state machines, and for **handshakes**, where a
value carries a "valid" and the receiver answers "ready". A transfer takes place when
both are 1, and no one needs to know the cycle in advance.

> **Not built yet.** pliron-circt begins at RTL. Dialects above `hw` would be the place
> for scheduling and handshakes.

## Synthesis for an accelerator

- **Constants.** If a weight is fixed for ever, the multiplier shrinks to a few adders.
  `x × 7 = (x << 3) − x` is one subtraction. A synthesis tool finds much of this by
  [propagating constants](synth.md#the-counter-as-ands), and all of it only if it knows
  that this is a multiplication.
- **Carry-save.** Inside a column of sums, there is no need to finish any carry. Keep
  two rows, and add them once at the bottom.
- **Width inference.** The sum of 256 products of 16 bits needs 16 + 8 = 24 bits. One
  bit too many costs 65,536 full adders. One too few is a wrong answer.
- **Time against space.** An operation that is needed every fourth cycle can be shared
  by four users, for a mux.

## The other edge

Look at the array once more. Its multipliers hold weights in registers, and most of the
energy still goes into *moving* numbers: from main memory to the buffer, from the buffer
to the edge. What if the memory that holds the weights did the multiplication itself?
The [next part](memory-arrays.md) opens the memory, and then lets it compute.

## Check yourself

<details>
<summary>An accelerator makes 80% of a program 50 times faster. How much faster is the whole?</summary>

1 / (0.2 + 0.8 / 50) = 4.6 times. Making it a million times faster would give 5.

</details>

<details>
<summary>In a systolic array of 128 × 128 with 8-bit inputs and weights, how wide must a column's sum be?</summary>

A product has 16 bits, and 128 = 2⁷ of them add up to 7 more: 23 bits.

</details>

**Read more:** [[Dal20]](bibliography.md#dal20); [[Kun82]](bibliography.md#kun82), nine
pages that still read well; [[Jou17]](bibliography.md#jou17).
