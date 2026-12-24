# From papers to real chips

[Ambit and its successors](processing-in-dram.md) assume a DRAM chip that nobody sells.
What can be done with chips that exist? This chapter covers the second half of the
SAFARI group's work: logic *near* the memory, experiments on ordinary DRAM, and the
obstacles they met.

## Logic beside the memory

The bits of a memory chip have a wide road inside, and a narrow one to the outside. Put
a small processor *before* the narrow part, and it sees the full width.

**Stacks.** Memory dies can be [stacked on a logic die](packaging.md). **Tesseract**
[[Ahn15a]](bibliography.md#ahn15a) puts simple cores there, one for each part of the
memory, for computing on large graphs. Such work jumps around in memory, and caches help
little. A core does not fetch remote data. It sends the *task* to the core that owns
them.

**Single instructions.** Moving whole programs is hard, so why not single operations?
With **PIM-enabled instructions** [[Ahn15b]](bibliography.md#ahn15b), a program says
"add to this address", and the hardware decides where. If the data are in a cache, the
processor does it. If not, the memory does. The program stays as it was. The lesson: *in
memory* is not always better, and the answer can change from one moment to the next.

**Phones and laptops.** With Google, the group measured a browser, a machine-learning
library, and video playback and recording [[Bor18]](bibliography.md#bor18). A few simple
functions, such as rearranging blocks of pixels, caused much of the traffic. By the
authors' estimate, moving these into memory saves on average 55% of the energy, and 54%
of the time.

**Which programs gain?** **DAMOV** [[Oli21]](bibliography.md#oli21) sorted 77,000
functions from 345 programs by the *reason* why they wait for memory. Some lack
bandwidth, others suffer from latency, others only from a small cache. Each needs a
different cure.

## A product, measured

The French company UPMEM was the first to sell a general one. Each chip has 8 small
processors, and each processor has a 64 MB bank of DRAM to itself. The group tested a
machine with 2556 of them, and wrote a set of 16 programs for it, **PrIM**
[[Gom22]](bibliography.md#gom22). Their conclusions deserve to be learned by heart:

1. **It is limited by computing, not by memory.** This is the reverse of a normal
   computer. The programs that fit best are those that were limited by memory before.
2. **Simple operations only.** The hardware can add, but multiplies and handles
   fractions in software, at a tenth of the speed or less.
3. **Little talk.** The processors cannot speak to each other. All goes through the
   host.

Where these hold, in 10 of the 16 programs, the machine beat a graphics card, by 2.5
times on average. Elsewhere it did not.

Now note the second point from the view of this book. A processor in a DRAM process has
few and slow transistors. **Every gate counts, and which gates to include is a synthesis
question.**

## Making ordinary DRAM compute

Now the most surprising part. **DRAM chips from the shop can already do it.**

A standard prescribes how long to wait between commands. What if one does not wait? Send
ACTIVATE, then PRECHARGE, then ACTIVATE for another row, much too fast. The first row
has no time to close, and now several are open. ComputeDRAM, from Princeton, first
showed copying, AND and OR in this way [[Gao19]](bibliography.md#gao19).

Why should *more* than two rows open? The answer that the SAFARI group proposes lies in
the row decoder. It works in stages, and each decodes a few bits of the address. If the
old choice of each stage is still held when the new one arrives, *all combinations* are
selected. Two addresses that differ in five stages open 2⁵ = 32 rows.

On this basis, the group showed the following on real DDR4 chips:

- **A complete set of gates** [[Yuk24a]](bibliography.md#yuk24a). Neighbouring subarrays
  share sense amplifiers, each using one side. Open rows in both, and one side gets the
  inverse of the other: NOT, with 98.4% correct results on average. Fill the rows on one
  side so that they give a voltage just below "all ones", and the amplifier *compares*:
  that is an AND. With a voltage just above "all zeros", it is an OR. With 16 inputs,
  about 95% of the results were correct.
- **Larger majorities, and many copies** [[Yuk24b]](bibliography.md#yuk24b). With up to
  32 open rows, one can copy a row to 31 others at once, and vote among 5, 7 or 9.

A success rate below 100% needs explaining, and first principles suffice. With *k*
copies of each input, and *N* open rows, the smallest lead in a vote is *k* cells. The
bit line moves by

```text
             V        k · C_cell
movement  =  ─ · ─────────────────────
             2   C_line + N · C_cell
```

Use our numbers (10 fF, 80 fF, 1.1 V), and put the measured averages beside them:

| Vote | Open rows | Copies of each input | Smallest movement, our model | Correct cells, measured |
|---|---:|---:|---:|---:|
| of 3 | 4 | 1 | 46 mV | the next row is 31% higher |
| of 3 | 32 | 10 | 138 mV | 99.0% |
| of 5 | 32 | 6 | 82 mV | 79.6% |
| of 7 | 32 | 4 | 55 mV | 33.9% |
| of 9 | 32 | 3 | 41 mV | 5.9% |

The model is crude, but it puts them in the right order. *The more inputs, the smaller
the lead. The more copies, the larger.* The rows that are left over must not vote. They
are charged to half the supply first.

## Tools to find out

One cannot send forbidden commands with an ordinary computer, as its memory controller
refuses. Two open tools of the group do it with an FPGA:

- **DRAM Bender** [[Olg23]](bibliography.md#olg23) sends any command at any time to a
  real memory module, from a program in C++ or Python.
- **PiDRAM** [[Olg22]](bibliography.md#olg22) goes on to a complete system: a RISC-V
  processor on the FPGA, with a memory controller that knows the new commands, and the
  software to use them. Copying with RowClone became 14.6 times faster *seen from the
  program*, although all caches had to be flushed clumsily. The additions to the
  hardware took 388 lines of Verilog.

## The obstacles

**Disturbed neighbours.** In 2014, the group showed that opening a row again and again
makes the neighbouring rows lose bits: [**RowHammer**](rowhammer.md)
[[Kim14]](bibliography.md#kim14). Computing in DRAM is nothing *but* opening rows. The
newer study, **PuDHammer** [[Yuk25]](bibliography.md#yuk25), tested 316 chips. Opening
several rows at once is far worse: in the extreme case, the first bit flipped after 158
times *fewer* operations. A standard protection, adapted to this, cost 48% of the
performance on average. The compute rows are few, and they are opened all the time. *A
compiler that saves activations also saves data.*

**Errors.** [Error-correcting codes](logic-in-memory.md#an-honest-account) do not
survive a majority. Smaller cells vary more. In SIMDRAM's own simulations with 22 nm
technology, a vote of three never failed with ±5% variation, but in 0.4% of the trials
with ±10%, and in 4.5% with ±20%.

**The rest of the computer.** Where are the operands? Two rows that are neighbours for
the program may be in different subarrays. Does a cache hold a newer copy? Who turns the
numbers from horizontal to vertical? SIMDRAM adds a unit for that beside the memory
controller. PiDRAM was built because simulations hide such questions.

**The manufacturers.** Only the chips of one maker could do all the gates in the first
study. Another's did just NOT, and in a third's nothing was seen, perhaps because they
ignore commands that come too early. No data sheet promises any of it.

**The programmer.** Nobody wants to write row numbers. **DaPPA**
[[Oli23]](bibliography.md#oli23) lets one write a computation with patterns such as
*map*, *filter* and *reduce*. The same text is compiled for UPMEM's processors and for a
machine like SIMDRAM.

## Where this leaves us

Put the obstacles into the language of this book:

| Obstacle | As a task for a compiler |
|---|---|
| each activation costs time, energy, and wears on neighbours | fewer commands |
| three rows are destroyed | respect effects, allocate rows |
| wide votes fail more often | a cost for each gate that includes its *reliability* |
| each chip can do something else | a *library* that describes the target |
| nobody checks a µProgram | prove it equal to its specification |

Libraries, costs, covering, proof: it is the list of contents of this book's middle
part. [The next chapter](pim-pliron.md) takes this literally.

## Check yourself

<details>
<summary>Why does a DRAM processor that multiplies slowly still beat a graphics card at some tasks?</summary>

Because those tasks hardly multiply. They wait for data, and each of the 2556 processors
has its own bank, with nobody else in the queue.

</details>

<details>
<summary>Four rows are open, and only three hold inputs. What should the fourth hold?</summary>

Something that does not vote: half the supply voltage. With a 0 or a 1, it would favour
one side.

</details>

**Read more:** [[Gom22]](bibliography.md#gom22) for honest measurements of a product;
[[Mut24]](bibliography.md#mut24) for a short summary of the recent work.
