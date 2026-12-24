# GPUs: one instruction, many numbers

A [processor](cpu.md) spends 70 pJ on an instruction, and 0.1 pJ on the addition in it.
The simplest remedy: let one instruction do many additions.

## From pixels to a principle

A picture has millions of pixels, and each goes through the same short program. The
order does not matter, and the result of one pixel is not needed by the next. So *nobody
waits for a single pixel*. Only the total counts. That turns the design of the processor
upside down:

| | CPU | GPU |
|---|---|---|
| Goal | finish one task early (latency) | finish many tasks per second (throughput) |
| When data is late | guess, reorder, work ahead | switch to another thread |
| Area spent on | prediction, scheduling, caches | arithmetic units and registers |
| One instruction works on | one to 16 numbers | 32 or 64 threads, one number each |

NVIDIA's *Tesla* architecture of 2006 united this into one design that ran both graphics
and general programs [[Lin08]](bibliography.md#lin08).

## Sharing the instruction

Do the arithmetic. Say the overhead of an instruction is 70 pJ, and a floating-point
operation 4 pJ. For one number, 5% of the energy is useful. If 32 threads share the
instruction, it is 32 × 4 = 128 pJ of 198, or 65%. It is a little worse in reality,
since the registers must be read 32 times.

All 32 threads go through the program in step. What if an `if` sends some of them one
way and the others the other way? Then the machine does both ways, one after the other,
with a **mask** that switches off the threads that are not concerned. This is exactly
the hardware view of `if` that we know from [muxes](combinational.md): *both sides
exist, and a select signal chooses*.

## Hiding the memory

Main memory answers after hundreds of cycles. A CPU hides this with large caches and
prediction. A GPU has *other work to do*: it keeps dozens of groups of threads ready,
and starts another group in the next cycle. The price is that all threads' registers
must be on the chip all the time. That is megabytes of registers in a large GPU, more
than the caches of many CPUs.

And hardly anything is guessed, so there are few of the [critical
loops](cpu.md#critical-loops). If an addition takes four cycles, the group waits and
others fill the gap. **An execution unit may be pipelined as deeply as one likes.** GPUs
therefore run at a moderate clock and voltage, with slow, small, tight cells, and gain
by number. Because of V², two units at a lower voltage beat one at a high voltage.

## Synthesis for a GPU

A GPU is a small number of different blocks, repeated thousands of times. This changes
the economics of optimization.

- **Every gate counts by the thousand.** One AND node saved in a multiplier that exists
  10,000 times is 10,000 gates. So the core arithmetic is worth a very expensive search:
  exact methods, and even machine learning for the shape of the prefix tree.
- **Share between formats.** The same multiplier has to serve 32-bit, 16-bit and 8-bit
  numbers. A 24-bit multiplier for the fraction of a 32-bit number can be *cut* into
  smaller ones by forcing some rows to zero. Working out which rows, and hiding the
  muxes off the critical path, is a typical synthesis problem.
- **Fused multiply and add.** `a × b + c` is one unit. The product is not finished
  first. It stays as [two rows](arithmetic.md#multiplying), c is added as a third, and
  there is one carry chain at the end instead of two. A tool can do this only if it sees
  the multiplication *and* the addition as such. It is the strongest example of the
  rule: keep the high level until you have used it.
- **Hierarchy.** Nobody synthesizes a chip with a hundred thousand million transistors
  at once. One block is built, finished and stamped out. The compiler needs to keep
  [modules and instances](hw.md) apart, and sizes that are parameters.
- **Repair by leaving out.** With so many equal blocks, a few may be broken. They are
  switched off, and the chip is sold with fewer. So yield, which [punishes large
  chips](crystals.md#yield-or-why-size-is-money), is tamed by regularity.
- **Wires and heat.** The crossbar between units and memory is a problem of
  [placement](physical.md) and packaging, with
  [HBM](packaging.md#the-unit-of-account-energy-and-density-at-the-edge) alongside. The
  power, some 1000 W, is a problem of [delivery](gan-devices.md#gan-and-the-computer).

## Small numbers

For neural networks, 32 bits are more than needed. How much does a smaller format save?
A multiplier of n bits has n² ANDs in its rows. So:

```text
24-bit fraction (32-bit float):  576
11-bit fraction (16-bit float):  121      about 5 times smaller
 8-bit fraction (bfloat16):       64      9 times
 4-bit integer:                   16      36 times
```

Much of the progress of GPUs in artificial intelligence came from here, and not from
smaller transistors. The memory traffic falls as well, in proportion to n.

## Check yourself

<details>
<summary>Half of 32 threads take an <code>if</code>, and the other half the <code>else</code>. Both sides are equally long. What part of the arithmetic is wasted?</summary>

Half. Both sides are executed by all 32 lanes, and in each, 16 are masked.

</details>

<details>
<summary>Why can a GPU use slower, smaller cells than a CPU?</summary>

Its units may be pipelined, because threads that do not depend on each other fill the
pipeline. So no single path is as critical. The total throughput comes from the number
of units.

</details>

**Read more:** [[Lin08]](bibliography.md#lin08); [[Hor14]](bibliography.md#hor14);
[[PH]](bibliography.md#ph) on data-level parallelism.
