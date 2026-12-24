# Superconductors

This chapter leaves semiconductors altogether. Its switch has no gap to climb, no
channel, and no gate in the usual sense. It also changes logic synthesis more than
anything else in this part. If you want to see which habits of synthesis are logic and
which are only CMOS, read this one.

## Two facts

**1. No resistance.** Below a certain temperature, 9.2 K for niobium, the electrons of
some metals form pairs, and all pairs share a single quantum wave. Single electrons can
be scattered. A shared wave cannot lose a little energy here and there: it is all or
nothing. So the current flows for ever.

**2. Magnetic flux comes in pieces.** Take a ring of superconductor. The wave must join
up with itself after going round, so it can make only a whole number of turns. That
forces the magnetic flux through the ring to be a multiple of

```text
Φ₀ = h / 2q = 2.07 × 10⁻¹⁵ volt-seconds
```

the **flux quantum**. Nature offers a digital quantity, for free. A ring with no quantum
in it is a 0, and a ring with one is a 1.

## The switch

Interrupt the superconductor by a layer of insulator about 1 nm thick. The pairs tunnel
through. This is a **Josephson junction** [[Jos62]](bibliography.md#jos62). Up to a
critical current, there is no voltage across it. Push it over the limit for a moment,
and the wave slips by exactly one turn. One flux quantum passes, and there is a short
voltage pulse, of which the *area* is always Φ₀: about 1 mV for 2 picoseconds.

The energy used is about critical current × Φ₀. For 0.1 mA:

```text
2 × 10⁻¹⁹ joules
```

which is a few thousand times less than the 1 fF wire of [our first
chapter](electronics.md#why-a-gate-takes-energy). And a pulse travels along a
superconducting line at a good part of the speed of light, *without loss*. The problem
that dominates modern chips, charging wires, is gone.

## The bill

**Cooling.** To remove 1 W at 4.2 K takes at least 70 W at room temperature, by the laws
of thermodynamics, and several hundred to a thousand in practice. That eats up much of
the gain, but not all of it. A small computer is not worth a refrigerator, and a
building full may be. Holmes and others work out the balance
[[Hol13]](bibliography.md#hol13).

**Size.** The flux quantum needs a ring of a certain inductance, so rings cannot shrink
at will. Chips hold up to about a million junctions, where silicon has a hundred
thousand million transistors.

**Memory.** There is no good dense memory at 4 K. This may be the hardest of the three.

## Logic with pulses

In **RSFQ**, *rapid single flux quantum* logic [[LS91]](bibliography.md#ls91), a 1 is a
pulse between two ticks of the clock, and a 0 is the *absence* of a pulse. Now think
about what this does to a gate. How does an AND know that an input is 0? Nothing
arrives. It can only wait until the time is up. Hence:

**Every logic gate has a clock.** Pulses arrive and are stored in rings. The clock tick
asks for the result, and empties the rings. Each gate is a small flip-flop.

Everything that you learned about synthesis now changes:

| | CMOS | RSFQ |
|---|---|---|
| A gate without a clock | normal | only mergers, splitters and lines |
| Depth of the logic | delay, in picoseconds | delay, in **clock cycles** |
| Two inputs with different depths | harmless | **wrong result**: they arrive in different cycles |
| Fanout of 2 | a wire with two ends | an extra element, the **splitter**, as a pulse cannot be shared |
| NOT | the cheapest gate | a clocked gate like the others |
| XOR | expensive | about as cheap as AND |
| Clock network | reaches the registers | reaches every gate |
| Clock rate | a few GHz | tens of GHz |

### Path balancing

The third line creates a whole branch of synthesis. All paths from the inputs to a gate
must have *the same number of gates*. Where one is shorter, D flip-flops are put in to
pad it.

Take `y = (a & b) & c`. The inputs a and b pass the first gate in cycle 1. The input c
must wait, so it needs one flip-flop. Now join 32 inputs by a chain of 31 ANDs. The last
input needs 30 flip-flops, the one before it 29, and so on: 30 × 31 / 2 = 465 flip-flops
for 31 gates. A balanced tree computes the same function, also with 31 gates, and needs
none.

So in this technology a balanced tree is not only faster, but *much smaller*, and a
mapper must count padding as area. Pasandi and Pedram's mapper does, with dynamic
programming, and reports 21% less overhead on average [[PP19]](bibliography.md#pp19).
Compare that with pliron-circt's [strict AIG](synth.md#the-strict-aig), which builds
wide ANDs as trees. That was done for speed. Here it would save most of the chip.

There is a bonus. A circuit in which every path is balanced is a perfect
[pipeline](sequential.md): a new input can enter in each cycle. But feedback, as in a
counter, has to go round in many cycles.

### Majority

**AQFP**, the *adiabatic quantum flux parametron* [[Tak13]](bibliography.md#tak13),
represents a bit by the *direction* of a current, 1 to the right and 0 to the left. Its
clock is an alternating current that raises and lowers the energy barrier gently, so
that almost nothing is lost, down to about 10⁻²¹ J for each junction.

What gate is natural here? Let three currents meet in one wire. The direction of the sum
is the direction of *at least two of the three*: the **majority**. It costs no more than
an AND, which is the majority with one input fixed at 0. OR has it fixed at 1:

```text
maj(a, b, 0) = a & b          maj(a, b, 1) = a | b
```

An inverter is a transformer wound the other way, and costs almost nothing. So a tool
that thinks in ANDs wastes a third of each gate. The right graph has majority nodes.
This is the **majority-inverter graph** of Amarù, Gaillardon and De Micheli
[[AGM16]](bibliography.md#agm16), explained [in the next
part](cost.md#majority-has-its-own-algebra).

## Is it real?

RSFQ circuits are in use in small numbers, as very fast converters and in voltage
standards. Bit-serial processors have run at 50 GHz, and a 4-bit AQFP processor [has
been shown](https://doi.org/10.1109/JSSC.2020.3041338). A growing use is control and
readout next to **quantum computers**, which sit in the cold anyway.

A **quantum bit** of the superconducting kind is made with the same Josephson junction.
But quantum computing is not logic in this book's sense. Its gates must be reversible
and act on superpositions. Classical synthesis does appear there as a helper: to run a
Boolean function on a quantum computer, the function is first written with few ANDs, as
XOR is cheap and AND is very expensive.

## Check yourself

<details>
<summary>How many balancing flip-flops does the chain <code>((a&b)&c)&d</code> need, and how many does the tree <code>(a&b)&(c&d)</code>?</summary>

The chain: 1 for c and 2 for d, so 3. The tree: none. Both have 3 ANDs.

</details>

<details>
<summary>Why is the sharing of common logic, which always pays in CMOS, sometimes a loss here?</summary>

A shared gate has a fanout of two, which costs a splitter. If its users are at different
depths, it costs balancing flip-flops as well. Two copies may be cheaper.

</details>

**Read more:** [[LS91]](bibliography.md#ls91); [[Hol13]](bibliography.md#hol13);
[[PP19]](bibliography.md#pp19).
