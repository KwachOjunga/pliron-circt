# Gallium nitride: can it compute?

Take the [seven requirements for a logic
switch](transistors.md#what-a-logic-switch-must-do) and hold GaN against them. On and
off: excellent. Gain: good. Then comes the fifth: *both kinds, n and p, of similar
strength.*

## The hole problem

| | Electrons | Holes | Ratio |
|---|---:|---:|---:|
| Silicon, bulk | 1400 | 450 | 3 |
| Germanium, bulk | 3900 | 1900 | 2 |
| GaN, in the thin layers used | 2000 | 10 to 20 | 100 or more |

A p-channel transistor of equal strength would have to be a hundred times wider. It
would then have a hundred times the capacitance, which the gate before it must drive. So
one either builds gates without holes, or accepts slow ones, or borrows the holes
elsewhere. All three are done.

## Way 1: only electrons

Before CMOS, silicon chips were made with n-channel transistors only. The same circuits
return. The pull-up is a *normally-on* transistor, which GaN offers for free, with its
gate tied to its own source, so that it gives a constant current. The pull-down is a
normally-off one. This is **direct-coupled FET logic** (DCFL).

```text
        supply
          |
   [ always on ]     the load: weak, constant current
          |
          +------ output
          |
 in ---[ normally off ]
          |
        ground
```

Input high: both conduct. The pull-down must be several times stronger, and wins. The
output is low, *but not quite zero*, and a current flows all the time. Input low: the
load pulls the output up.

This is **ratioed** logic: it works because one device is stronger than another, and not
because one is off.

A thesis at MIT describes such circuits on silicon wafers, from inverters up to
flip-flops and memories, for [work at 500
°C](https://dspace.mit.edu/server/api/core/bitstreams/23d0c111-b66a-49df-ae78-e7f12ba887e4/content).

## Way 2: slow holes

Zheng and others integrated both kinds in GaN in 2021 and showed a complete family of
complementary gates, a latch and a ring oscillator [[Zhe21]](bibliography.md#zhe21). The
holes collect under the p-GaN that is already on the wafer for the normally-off gates.
In 2026, Yu and others used polarization in place of magnesium to supply the holes, and
reported a delay of 10.4 ns per stage, which they call a record for such circuits
[[Yu26]](bibliography.md#yu26).

Compare: a gate in a modern silicon process takes around 10 *pico*seconds. That is a
factor of a thousand. These circuits are not for processors. They control the power
switch next to them, where 10 ns is quick enough, and where a low standby power is worth
having.

## Way 3: borrow silicon's holes

Bond a thin layer of silicon on the GaN wafer, and make the p-channel transistors there.
Intel reported [a library of digital circuits of this
kind](https://pcim.mesago.com/nuernberg/en/pcim-insights/pcim-magazine/300-mm-GaN-chiplets-for-high-power-density.html)
on 300 mm wafers, with inverters, gates, multiplexers and flip-flops, and an inverter
delay of about 33 ps. The purpose is, again, a power chiplet with its brain on board.

## What changes for a synthesis tool

This is the instructive part. Suppose you have a DCFL library, and give it to a flow
that was tuned for CMOS. The AIG is the same. Boolean algebra does not know about
gallium. But **the cost model is wrong in nearly every line**:

| | CMOS | DCFL |
|---|---|---|
| Power when idle | small, leakage | about half of the gates draw current, all the time |
| What to minimize for power | switching activity | the **number of gates**, whatever they do |
| Favourite gate | NAND: slow holes in parallel | **NOR**: pull-downs in parallel, one load for any number of inputs |
| Transistors in an n-input gate | 2n | n + 1 |
| Pull-downs in series | normal | dangerous: each one raises the low level |
| Rising and falling edge | about equal | rising is much slower, as the load is weak |
| Fanout | costs delay | costs delay and noise margin |

It follows, step by step:

1. **Use wide NORs.** A 4-input NOR costs five transistors and one load current, and
   saves two or three smaller gates.
2. **Count in NOR terms.** An AND of inverted inputs is a NOR: `~a & ~b = ~(a | b)`. So
   each node of an AIG *is* a NOR, given the inverse of its inputs. The question becomes
   how few inverters are needed. This is called **phase assignment**, and it is a real
   optimization problem.
3. **Share everything.** A copy of a gate that would be made to gain speed in CMOS costs
   power for ever.
4. **Stop the current.** An idle block should be cut off from its supply, as [clock
   gating](sequential.md) is not enough.

You can do much of this with standard tools, by writing the truth into the [Liberty
file](netlist.md#liberty-the-catalogue): a table of cells with many NORs, no wide NANDs,
and high leakage figures for each state. ABC then maps for *area*, which is a stand-in
for the number of loads. pliron-circt's reader takes the functions of the cells from the
library and does not assume CMOS anywhere, so its netlist and its proofs would be just
as valid.

What pliron-circt has *not* is a GaN library, or a cost other than what ABC offers.
Making such a library, even a simplified one, would be a good project for a reader.

## Would you want it?

| Situation | Answer |
|---|---|
| A processor for a phone or a server | no: the holes, the standby power, and the defects |
| A few hundred gates beside a power switch | yes, it is done today |
| Electronics at 300 °C or more: wells, engines, Venus | yes, together with [silicon carbide](sic.md) |
| Strong radiation | yes, it is a candidate |

GaN is a splendid partner for a silicon processor, and a poor replacement.

## Check yourself

<details>
<summary>Write a full adder's carry, <code>ab | bc | ac</code>, using only NORs.</summary>

As a product of sums it is `(a|b) & (b|c) & (a|c)`, which equals `~( ~(a|b) | ~(b|c) |
~(a|c) )`. That is four NORs: three with two inputs, one with three. In DCFL it has 3 +
3 + 3 + 4 = 13 transistors and 4 loads.

</details>

<details>
<summary>In DCFL, does a circuit that does nothing use less power than one that works?</summary>

Hardly. The load current flows in each gate with a low output, whether anything changes
or not.

</details>

**Read more:** [[Zhe21]](bibliography.md#zhe21); [[Yu26]](bibliography.md#yu26). On
logic without p-channel devices, see the older chapters of [[WH]](bibliography.md#wh) on
ratioed circuits.
