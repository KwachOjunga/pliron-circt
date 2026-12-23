# State: the seq dialect

Everything that remembers lives in the `seq` dialect. If a design has no `seq`
operation, it has no memory. This makes the question "what is the state of this
design?" easy to answer: read off the list.

## Registers

`seq.compreg` is the plain register: at each rising edge it takes its input.

`seq.firreg` is a register with a reset. All the choices from [the chapter on
resets](sequential.md#starting-up-reset) are written on the operation: which
clock, which reset, whether it is asynchronous, whether it is active-high, and
the value it is reset to. The counter's register is one:

```text
count: i4 = reg(clk, next = %1, reset = rst sync active_high -> 4'd0)
```

Its meaning, at every rising edge of `clk`:

```text
if rst is active:  count := 0
else:              count := %1
```

With an asynchronous reset, the first line applies at once, and not only at the
edge.

There is no enable input. A register with an enable is a register whose input is
a mux that chooses its own output:

```text
%1: i4 = mux en ? %0 : count
```

Fewer kinds of register mean fewer rules, and the priority between reset and
enable cannot be ambiguous.

## Clocks

A clock has the type `!seq.clock`. It can be connected to registers and
memories, and to very little else.

`seq.clock_gate` switches a clock off while an enable is 0, which saves energy:
registers that get no clock do not switch. You might think that an AND gate
between clock and enable would do. It would not. If the enable changed while the
clock is 1, the output would have a short false pulse, a **glitch**, and some
registers might react to it. Real clock gates contain a latch that prevents
this. The separate operation makes sure that nobody "simplifies" it into an AND.

## Memories

`seq.hlmem` declares a memory, for example of 16 words with 8 bits each. ("hl"
is for *high-level*.) `seq.hlmem_read` and `seq.hlmem_write` are its ports. They
work at the clock edge, so a read gives its result one cycle later.

Every memory must state two policies:

| Policy | Question | Answers |
|---|---|---|
| `read_during_write` | A word is read and written at the same edge. What does the read give? | `read-first`, `write-first`, `undefined` |
| `write_conflict` | Two ports write different values to one word at the same edge. What is stored? | `last-wins`, `undefined` |

An address beyond the end is covered too: such a write does nothing, and such a
read gives an unspecified value.

### Why not just use registers?

A memory of 16 words of 8 bits *could* be 128 flip-flops, a decoder and a large
mux. For a memory this small, that is what pliron-circt builds
(`lower_memories`). But for thousands of words, a factory offers ready-made
memory blocks, which are far denser. Once the memory has been broken into
flip-flops, nobody can recognize it any more. So the IR says "memory" for as long
as possible.

> **Not built yet.** Using ready-made memory blocks. There is only a first
> placeholder for it, `lower_memory_to_macro`.

## Check yourself

<details>
<summary>A design has one <code>seq.firreg</code> of type <code>i8</code> and one <code>i1</code>. How many different states can it be in?</summary>

There are 9 bits, so 2<sup>9</sup> = 512.

</details>

**Read more:** [[HH]](bibliography.md#hh) chapter 3 for flip-flops and
registers, chapter 5 for memory arrays.
