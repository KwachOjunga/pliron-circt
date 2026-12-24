# Charge, voltage and current

So far a wire was a 0 or a 1, and a gate was a formula. This part of the book goes
underneath. It starts from electric charge and ends with a transistor, and it takes
no step without a reason. Why bother, in a book about logic synthesis? Because every
cost that a synthesis tool minimizes (area, delay, energy) is physics. A tool tuned
for one kind of physics gives poor results on another.

You need only school arithmetic. The numbers in Parts VI to VIII come from a small
script, `pliron-circt-book/examples/numbers.py`. Run it, and change the inputs.

## Four ideas

**Charge.** Electrons carry a fixed negative charge, called −q. Equal charges push
each other away, and opposite charges attract. One electron carries very little: a
current of one millionth of an ampere is about six million million electrons per
second.

**Field.** The push that a charge feels at some place is the **electric field**
there. A strong field pushes hard.

**Voltage.** Moving a charge against the field takes energy, as lifting a stone does.
**Voltage** is that energy per unit of charge. So a field is a slope: volts per
centimetre. One volt across a centimetre is a gentle hill. One volt across ten
nanometres is a million volts per centimetre, which is a cliff. Remember this. Chips
work at low voltages, but at enormous fields.

**Current.** Charge in motion: so much charge per second.

A convenient unit of energy follows. An **electronvolt** (eV) is the energy an
electron gains by falling through one volt.

## Three parts

Everything in a chip behaves as a mixture of three simple parts.

| Part | Rule | Picture |
|---|---|---|
| Resistor | V = I × R | a narrow pipe |
| Capacitor | Q = C × V | a bucket |
| Switch | connects or does not | a tap |

A **capacitor** is any two conductors with an insulator between them. Nobody has to
build one on purpose: every wire is a capacitor with its neighbours. Its size follows
from its shape:

```text
C = permittivity × area / distance
```

The **permittivity** says how well the insulator between the two supports the field.
Thin insulators and large areas give large capacitors.

A **resistor** follows from shape as well:

```text
R = resistivity × length / cross-section
```

## Why a gate takes time

A gate's output is a bucket (the wire, and the inputs it drives) filled through a
pipe (the transistor). To raise the voltage by V, a charge of C × V has to pass
through a resistance R. The current is about V / R. So:

```text
time ≈ charge / current = (C × V) / (V / R) = R × C
```

The voltage cancels. **The delay of a logic gate is a resistance times a
capacitance.** The exact factor in front depends on what "done" means. To the halfway
point it is 0.69.

This one line explains much of the [previous parts](netlist.md):

- a stronger cell has a smaller R, so it is faster, but its input is a larger C for
  the gate before it;
- a high fanout is a large C, so buffers help;
- a long wire is bad twice, since both its R and its C grow with its length. Its
  delay grows with the *square* of the length.

That last point became the central problem of modern chips. The script compares a
thick wire with a thin one, both of copper:

| Wire, 1 mm long | Delay |
|---|---:|
| 1 µm × 1 µm | about 0.7 ps |
| 20 nm × 40 nm | about 1300 ps |

The real thin wire is worse still. Electrons bump into its walls, and part of its
width is taken by a lining that keeps the copper in place. This is why chips have thick wires on top for long
distances, why a placer works so hard to keep connected cells close, and why
[repeaters](netlist.md#constants-and-buffers) are put into long wires. Cutting a wire
into n pieces turns one n² into n times 1².

## Why a gate takes energy

Filling a capacitor from a supply of voltage V moves a charge C × V through V volts.
The supply gives C × V². Half of it ends up in the capacitor. The other half becomes
heat in the pipe, *however wide the pipe is*. Emptying the bucket turns the stored
half into heat too. So one full cycle costs

```text
energy = C × V²
```

and a chip with many such nodes uses

```text
power = activity × C × V² × frequency   +   leakage
```

**Activity** is the fraction of nodes that switch in a cycle. Try real numbers: a
thousand million nodes of 1 femtofarad each, 0.7 V, 3 GHz, and 10% active. The result
is about 150 watts, and we have a hot processor.

Look at what each layer of the system can do about it:

| Term | Who can lower it |
|---|---|
| C | smaller transistors, shorter wires, fewer gates |
| V, which counts twice | a better transistor, one that switches with less voltage |
| activity | synthesis and architecture: do not compute what is not needed |
| frequency | architecture: more work side by side, each part slower |
| leakage | the material and the transistor |

The V² is why the search for a better switch is mostly a search for a switch that
works at a lower voltage.

## Is there a lowest price?

Landauer showed in 1961 that *erasing* a bit must release at least k × T × ln 2 of
heat [[Lan61]](bibliography.md#lan61). At room temperature that is 3 × 10⁻²¹ joules.
Our 1 fF node at 0.7 V uses about 170,000 times more. So today's chips are far from
that limit. What limits them is not logic but practice: a bit must be large enough to
stand out from noise, and to charge a wire.

## Check yourself

<details>
<summary>A chip's supply drops from 1.0 V to 0.7 V. What happens to the switching energy?</summary>

It falls to 0.7² = 0.49. A 30% lower voltage halves the energy.

</details>

<details>
<summary>Can a stronger transistor lower the energy of one switching event?</summary>

No. R is not in C × V². The stronger transistor only does it faster, and its own
larger capacitance adds a little.

</details>

<details>
<summary>A wire of 4 mm has a delay of 16 units. What if it is cut into four pieces with repeaters?</summary>

Each piece of 1 mm takes 1 unit, so 4 units, plus the delay of the repeaters.

</details>

**Read more:** [[WH]](bibliography.md#wh) on delay, power and wires;
[[HH]](bibliography.md#hh) chapter 1.
