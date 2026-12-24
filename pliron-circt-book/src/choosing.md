# Choosing a substrate

This chapter puts the part together. It is a reference to come back to, and a method for
the next material that you read about in the news.

## One table

"Logic" means: is it sensible to build digital circuits of some size from it?

| Material | Its one great strength | What holds it back | Main use | Logic |
|---|---|---|---|---|
| [Silicon](silicon.md) | the oxide, both carriers, the industry | wires, 60 mV | nearly everything | yes |
| [SiGe, Ge](germanium.md) | fast holes, fits on silicon | small gap | strain, radio, light detectors | as a part of CMOS |
| [GaN](gan.md) | electron gas without dopants, high field | holes, defects | chargers, radio, lamps | small, beside power switches |
| [SiC](sic.md) | high field, heat, real wafers | traps at the oxide | cars, grid | small, in extreme heat |
| [GaAs, InP](iii-v.md) | light electrons, shines | no oxide, holes, price | lasers, phones, fibre | a little, very fast |
| [Ga₂O₃](ultrawide.md) | melt-grown, very high field | heat, no holes | power, in development | no |
| [Diamond](ultrawide.md) | heat, everything on paper | doping, size | heat spreaders | no |
| [2D layers, nanotubes](thin-materials.md) | perfect at 1 nm | contacts, growth | research | first processors shown |
| [IGZO and others](thin-film.md) | anywhere, cheap, no leakage | slow, no holes | screens, soon memory | small, flexible |
| [Superconductors](superconducting.md) | tiny energy, lossless wires | 4 K, size, memory | converters, quantum control | yes, with its own synthesis |
| [Photonics](photonics.md) | distance is free | no gain, large parts | data links | no |

## The method

For any proposal, ask in this order. Stop at the first bad answer.

1. **What is the job?** Power, radio, light, logic or memory. Take the [figure of
   merit](figures-of-merit.md) for *that* job.
2. **Which number is claimed, and is it for the material or for a device?** The mobility
   of a perfect flake is not the current of a transistor with contacts.
3. **What about the boundaries:** the insulator, the contacts?
4. **Are there both electrons and holes?** If not, what is the static power of a gate?
5. **Does it have gain?** Can one gate drive four others, and restore the level?
6. **How large is the wafer, and how many defects are there per cm²?**
7. **Can it go through a silicon factory?** Temperature, contamination.
8. **What will silicon be, when this is ready?**

Try it on a headline such as "new transistor a hundred times faster than silicon".
Question 2 usually answers it.

## What the substrate tells synthesis

Turn the table round. For somebody who writes compilers, what counts is not the material
but the *rules it imposes*. There are only a few:

| Rule | Who imposes it | What changes in the tool |
|---|---|---|
| Both kinds of switch exist | silicon, nanotubes, 2D pairs | the usual cost: area, delay, activity |
| Only one kind | GaN, SiC, IGZO | minimize the *number* of gates; prefer NOR |
| Transistors are few | anything young | share hardware over time, bit by bit |
| Each gate is clocked | RSFQ, AQFP | balance all paths |
| A fanout costs a part | RSFQ, AQFP | count splitters, share less |
| Majority is the natural gate | AQFP, spin | majority graphs |
| Some patterns are forbidden | nanotubes, tunnel FETs | constraints in the mapper |
| Crossing a boundary is expensive | chiplets, stacks | partition first |
| Corners are far apart | IGZO, 500 °C, 4 K | libraries and margins |

**The function never changes.** What the design computes, and the
[proof](equivalence.md) that the netlist still computes it, are the same on every
substrate. That is why it pays to keep the function (`hw`, `comb`, `seq`, `synth`) apart
from the realization (`netlist`), as pliron-circt does. A new substrate should need a
new library, a new cost, and perhaps a new pass, and not a new compiler.

## Check yourself

<details>
<summary>You need 5000 gates that work at 400 °C. Which material, and what do you minimize?</summary>

SiC (or GaN). With normally-on or n-only transistors, minimize the number of gates, for
static power and for yield. First ask whether the function can be made bit-serial, since
5000 gates is far above what has been shown.

</details>

<details>
<summary>Is a processor in superconducting logic a good idea for a phone?</summary>

No. The cooler has a fixed cost of kilowatts and a great weight. The gain grows with the
size of the machine. It suits a building.

</details>
