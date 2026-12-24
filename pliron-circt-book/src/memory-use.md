# Working with memory: what to keep in mind

We have opened the box. This chapter closes it again, and collects what you must know
when you *use* a memory: in a program, in a design in Verilog, or in a compiler. Each
point comes from the physics of the last chapters. If you forget one, you can derive it.

## When you write a program

| Keep in mind | Because | So |
|---|---|---|
| Memory comes in blocks of 64 bytes | a [burst](dram-system.md#four-commands) moves 8 × 8 bytes | put together what is used together |
| Order decides speed | [an open row](dram-system.md#three-kinds-of-access) is 18 times faster than conflicts | walk through arrays in the order in which they are stored |
| Most time goes into misses | [the average](memory-arrays.md#the-way-out-a-hierarchy) is ruled by the slowest level | make the working set fit into a cache |
| Following pointers is slow | [latency](dram-system.md#bandwidth-is-not-latency) cannot be bought | prefer arrays, or have several requests under way |
| Powers of two can be a trap | they [hit the same bank or set](dram-system.md#which-address-goes-where) | add some padding |
| Others share the memory | [the controller](dram-system.md#the-controller-has-to-choose) serves all | measure on a busy machine too |

## When you design hardware

**Ask first: registers, SRAM or DRAM?** Registers show all their bits at once, and cost
the most. An SRAM block is far denser, but gives one word for each port and cycle. DRAM
is on another chip, and answers after some 100 cycles or more, and *not always after the
same number*, because of conflicts and refresh. So the logic must be able to wait.

**Then settle these questions.** A wrong guess is a bug that may show only on
the chip:

| Question | Why it arises |
|---|---|
| When does the data of a read arrive: in the same cycle, or one or two later? | the array needs time, and most blocks have a register at the address or the output |
| What does a read give while the same word is written? | [the cell is on top of the hill](sram.md#ports) |
| What if two ports write to one word? | two drivers, one cell |
| What does the memory contain after power-on? | each ring falls to a random side |
| Does reset clear it? | no: a reset wire to each cell would make all cells larger |
| Can single bytes be written? | only if there are separate write drivers for them |
| What happens beyond the last address? | the decoder has no such word line |
| How many ports are needed? | [the area](sram.md#ports) grows about with their square |

If more ports are needed than there are, there are three ways out. *Copy* the memory,
for more reads. *Bank* it, when the addresses mostly differ. Or use it *twice in a
cycle*, with a faster clock.

**Plan for faults.** Large memories get spare rows, a self-test at power-on, and a
[code](dram-refresh.md#repairing-error-correcting-codes) for soft errors. The logic
around them needs to know what to do when an error cannot be corrected.

## When several share a memory

- **Copies disagree.** Two cores each have a cache, and one writes. The other must be
  told. This is **cache coherence**.
- **Order is not what you wrote.** Controllers and processors reorder accesses to be
  fast. Another core may see your two writes in the other order, unless you ask for a
  *fence*. This is the **memory model** of a machine.
- **A shared row is a shared fate.** One program can [slow down
  another](dram-system.md#the-controller-has-to-choose), measure what it does from the
  time of its own accesses, or [damage its data](rowhammer.md).

## What pliron-circt does with a memory

In Verilog, a memory is an array that is written at a clock edge:

```verilog
logic [7:0] mem [16];
always_ff @(posedge clk) begin
  if (we) mem[wa] <= d;
  q <= mem[ra];
end
```

What does `q` get if `wa` and `ra` are equal? The language answers it. All right-hand
sides are read first, and `<=` writes afterwards. So `q` gets the *old* value. The
importer writes this down. The memory becomes [`seq.hlmem`](seq.md#memories) with the
policy `read-first`. If two writes meet, the later one in the text wins: `last-wins`.

From there, `lower_memories` builds it out of registers, a decoder and a multiplexer,
and keeps to both policies. That is correct, and wasteful. This memory of 128 bits
becomes 128 flip-flops, and a flip-flop has some 20 transistors or more instead of 6. It
refuses memories of more than 65,536 words.

> **Not built yet.** Choosing a ready-made SRAM block. The compiler must then compare
> the *policy of the design* with the *behaviour of the block*. If the design says
> `read-first` and the block gives `undefined`, some logic must be added: compare the
> two addresses, and hold the old word back. If the design says `undefined`, any block
> will do. That is the use of writing policies down. They tell the compiler where it is
> free.

What lies *behind* the pins of a chip (DRAM, its commands, its refresh) is not modelled
in pliron-circt. A memory controller, however, is ordinary logic: counters, queues,
comparators, and a state machine. It can be written in Verilog, and synthesized as any
other design.

## Check yourself

<details>
<summary>A program adds up a large table twice as fast after someone swapped two loops. What happened?</summary>

It now walks along the rows as they are stored. All 64 bytes of each block are used, and
most accesses hit an open row.

</details>

<details>
<summary>A design works in simulation, but fails on the chip in the first cycles after power-on. The memory is suspected. Why?</summary>

In simulation it may have started with zeros. In the chip, each cell starts at random.
The design must not read a word before it has been written.

</details>

<details>
<summary>A block's data sheet says "read during write: undefined". May a compiler use it for a memory with the policy <code>undefined</code>? And for <code>write-first</code>?</summary>

Yes in the first case. In the second only with extra logic, which compares the addresses
and passes the new value around the memory.

</details>

**Read more:** [[PH]](bibliography.md#ph) on caches, coherence and virtual memory;
[[WH]](bibliography.md#wh) on SRAM blocks; [the seq dialect](seq.md).
