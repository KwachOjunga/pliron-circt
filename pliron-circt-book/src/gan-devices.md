# Gallium nitride: switches, radios and lamps

## The transistor

<figure>
{{#include figures/hemt.svg}}
<figcaption>A GaN transistor on a foreign wafer, not to scale. This one has a p-GaN gate, explained below.</figcaption>
</figure>

Source and drain touch the electron gas. The gate sits on top. A voltage on it adds
electrons to the gas below, or drives them out. Everything flows sideways, near the
surface. The distance from gate to drain sets the voltage it can hold.

## The awkward default

The electron gas is there without being asked. So the plain transistor conducts at zero
gate voltage. It is **normally on** (*depletion mode*). For a power supply that is
frightening: if the control circuit fails, or has not started yet, the switch is closed
and the current unlimited. One wants **normally off** (*enhancement mode*). There are
four ways, and each uses something from the last chapter:

| Way | The idea | The catch |
|---|---|---|
| Thin the barrier under the gate | below a few nanometres there is no gas | must be etched to within a nanometre |
| Put p-type GaN under the gate | its built-in voltage empties the channel | the gate is a diode: above about 6 to 7 V it is damaged |
| Put negative fluorine ions into the barrier | fixed charge repels electrons | they may move over the years |
| **Cascode**: add a small silicon transistor in series | the silicon one holds the GaN one off | two chips, and silicon's own limits |

The p-GaN gate and the cascode are the ones you can buy. The threshold of the first is
only about 1.5 V, so a disturbance of a volt or two may switch it on by accident. Its
driver must be close by, and that is a strong reason to put *logic on the GaN chip*.

## Why it switches so well

A switching power supply chops the current, thousands to millions of times each second.
Each time, energy is lost. Count the losses:

1. **While on:** current² × resistance. Little resistance, thanks to the [cube of the
   critical field](figures-of-merit.md#job-1-hold-a-high-voltage-and-conduct-well).
2. **While switching:** the charge of the gate and of the output must be moved in and
   out each time.
3. **Recovery:** a silicon power MOSFET contains a p–n diode. When it has conducted, it
   is full of holes and electrons, which have to be swept out, with a large pulse of
   current.

The first two pull against each other. A wider transistor has less resistance and more
charge. So one compares the *product*, resistance × charge, in which the width cancels.
GaN's is several times smaller than silicon's at the same voltage. The third loss is
absent, as there is no p–n diode in the path.

What does one gain? A coil or transformer has to store the energy of *one cycle*, power
/ frequency. Ten times the frequency means a tenth of the energy to store, and so a much
smaller coil. **That** is why a GaN phone charger is small. The transistor was never the
large part.

## What goes wrong

- **Trapping.** While the switch is off, the high field pushes electrons into traps at
  the surface and in the buffer. When it is switched on, they stay there for a while and
  repel the gas. The resistance is higher than the data sheet says, for microseconds or
  longer. This is **dynamic on-resistance**, or *current collapse*. Better surfaces,
  metal plates that spread the field, and careful doping with carbon have reduced it.
- **No safe breakdown.** A silicon transistor goes into avalanche above its limit, and
  usually survives. A lateral GaN one is destroyed. So makers leave a wide margin: a 650
  V part may only break at over 1000 V.
- **Heat.** The current flows in a layer of nanometres, below the gate, on a buffer that
  conducts heat badly. GaN on silicon carbide solves this, and GaN on diamond is being
  studied.
- **Voltage.** Lateral devices grow longer with the voltage. The market for lateral GaN
  lies between some tens of volts and about 650 V, with a few devices beyond. Above it,
  [silicon carbide](sic.md) rules.

**Vertical GaN** conducts straight down through the wafer. The voltage is then a matter
of thickness and not of area. The field peaks inside the crystal, away from the surface,
and avalanche is possible. It needs wafers of GaN, which are small and expensive. It is
being developed.

## GaN and the computer

This book is about logic. Why should a logic designer care about power switches? Because
of this calculation.

A large accelerator chip uses 1000 W at a little under 1 V. That is more than 1000
**amperes**. If the path to it has a resistance of only 0.1 milliohm:

```text
at  1 V:  1000 A,   loss = 1000² × 0.0001  =  100 W
at 48 V:    21 A,   loss =   21² × 0.0001  =  0.04 W
```

So power must travel at a high voltage and be converted at the last centimetre, or even
below the chip. The converter must be tiny and efficient, and so it must switch fast.
This is what GaN does best, and data centres are moving to 48 V and to 800 V between
racks for the same reason. The limit of a processor is often not how many gates it has,
but how much current can be brought to them.

## Radio

A transmitter needs a high voltage and a high frequency at the same time, and [Johnson's
limit](figures-of-merit.md#job-2-amplify-at-a-high-frequency) is 27 times higher in GaN.
In practice, one square millimetre of GaN gives five to ten times the power of gallium
arsenide. A high voltage also means a high impedance, which makes it easier to match to
an antenna. Base stations and radar use GaN on silicon carbide.

## Light

An LED is a p–n junction in which electrons and holes meet and give off the energy of
the gap. GaN alone gives ultraviolet. Add indium, which lowers the gap: about 15% gives
450 nm, **blue**.

Red and green lamps had existed for decades. Without blue there is no white, and no
full-colour screen. The missing pieces were a good crystal and p-type doping. In 1994
Nakamura and others showed a blue LED that was bright enough to be useful
[[Nak94]](bibliography.md#nak94). A white lamp is a blue LED under a yellow phosphor.
Akasaki, Amano and Nakamura received the Nobel Prize in Physics for 2014.

Rows of tiny GaN LEDs are now studied for a use much closer to our subject: carrying
data between chips, with hundreds of slow, cheap channels of light in place of a few
fast ones.

## Check yourself

<details>
<summary>A charger's switching frequency goes from 100 kHz to 1 MHz. What happens to the energy per cycle, and to the switching loss?</summary>

The energy that the coil must store falls to a tenth, so the coil shrinks. The number of
switching events rises ten times, so the loss does too, unless each costs less. This is
why the change became possible only with a better transistor.

</details>

<details>
<summary>Why is a cascode a compromise?</summary>

The gate that you drive is a robust silicon one, which is easy. But the silicon
transistor brings its recovery charge back in (a small one, since it is a low-voltage
part), adds a connection with inductance, and stops working when it is hot.

</details>

**Read more:** [[GaN18]](bibliography.md#gan18); [[Nak94]](bibliography.md#nak94).
