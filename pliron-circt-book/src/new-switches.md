# Switches that are not transistors as we know them

The [60 millivolt wall](transistors.md#the-60-millivolt-wall) has no material in it. To
get below, one has to change the *principle*. This chapter collects the serious
proposals. Most are research, and none has replaced CMOS in logic. They are worth
knowing because each questions a different assumption.

## Do not climb: tunnel

The 60 mV come from the spread of energies among electrons that climb a hill. A **tunnel
FET** has no hill to climb. Electrons in the filled band of the p-type source look
through a thin barrier at the empty band of the channel. The gate moves the bands. When
the filled states on one side line up with empty ones on the other, a current starts.
When they do not, there is nothing on the other side to go to. The gap cuts off the hot
tail of electrons.

Swings below 60 mV have been measured. But tunnelling is a rare event, so the *on*
current is small, often a hundredth of a normal transistor's, and the best swing appears
only at tiny currents. Ionescu and Riel review the field [[IR11]](bibliography.md#ir11).
Source and drain are also different, so the switch conducts one way only. Circuits that
pass signals in both directions stop working, and the
[library](netlist.md#the-cell-library) must be designed anew.

## Let the gate help: ferroelectrics

A **ferroelectric** contains dipoles that can be flipped by a field and stay flipped.
Salahuddin and Datta proposed in 2008 to use such a layer in the gate, in the unstable
region where its capacitance is effectively *negative*, so that the channel would see a
larger voltage step than the gate [[SD08]](bibliography.md#sd08). Whether this can be
done at speed without losses is still argued about.

In the meantime the material took off for another reason. In 2011 it was found that thin
**hafnium oxide**, which every factory already uses, becomes ferroelectric when it is
doped and annealed in the right way [[Bos11]](bibliography.md#bos11). A transistor with
such a gate remembers which way its dipoles point, so it is a *switch and a memory in
one*. We will meet it again in the chapter on [memory](memory.md).

## Move something: relays

A tiny mechanical switch, bent by an electric field, has an ideal off state, as there is
a gap of *air*. Its swing is nearly zero. It is slow (nanoseconds to microseconds), and
its contacts wear or stick.

> **For synthesis:** a relay is slow to move but quick to conduct. So one builds each
> function as *one large network of relays that all move at the same time*, instead of
> many gates in a row. The best logic has one level, however wide it is. This takes us
> back to Shannon's thesis [[Sha38]](bibliography.md#sha38), which was about relays, and
> to **binary decision diagrams**, which are drawings of exactly such networks.

## Use the spin

An electron is also a small magnet, which points up or down. A magnet with many aligned
spins keeps its direction without power. Two ideas follow:

- **A magnet as a memory** beside the logic. This one is in production, as
  [**MRAM**](memory.md#memories-that-change-a-resistance).
- **A magnet as the bit in the logic itself.** Proposals such as Intel's magnetoelectric
  spin-orbit device would switch a magnet with a voltage of about 0.1 V
  [[Man19]](bibliography.md#man19). A magnet that sums up the influence of its inputs
  computes the *majority*, just as [currents in AQFP](superconducting.md#majority) do.
  Waves of spin that meet do so too.

Magnets are slower to turn than a transistor is to switch, by ten times or more. In
return, a gate that keeps its state can be switched off at any time, without saving
anything first.

## The common thread

| Device | Its natural gate | What it upsets |
|---|---|---|
| CMOS | NAND, NOR | the reference |
| Tunnel FET | NAND, NOR, but one-way | pass gates |
| Relay | any network, one level | multi-level logic |
| Superconducting, spin, spin wave | majority | the AND-inverter graph |
| Ferroelectric transistor, memristor | logic with a stored operand | the line between logic and memory |
| Two-gate transistors (ambipolar) | XOR | XOR is expensive |

Read the middle column again. **The best "primitive" of logic synthesis is a property of
the device.** AND and NOT are a convention that suits CMOS. The survey by Testa and
others is about this question [[Tes19]](bibliography.md#tes19), and we take it up [in
the next part](cost.md).

## Check yourself

<details>
<summary>A device has a swing of 30 mV, and an on current 100 times lower than a MOSFET's. Where could it still win?</summary>

Where energy counts and speed does not: a sensor that works for years on a small
battery. At a low voltage, it leaks less and needs less energy for each operation.

</details>

<details>
<summary>Why is a one-level network best for relays, although it may need many more of them?</summary>

The delay is one mechanical movement for each level. Going from five levels to one makes
the circuit about five times faster. In CMOS a long series of switches is slow because
of R × C, but a relay's R is small compared with the time it takes to move.

</details>

**Read more:** [[IR11]](bibliography.md#ir11); [[Man19]](bibliography.md#man19);
[[Tes19]](bibliography.md#tes19).
