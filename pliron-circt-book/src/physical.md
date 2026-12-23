# From netlist to GDSII

> **Not built yet.** Everything in this chapter is planned. The project intends to
> drive existing open tools, above all OpenROAD
> [[OR]](bibliography.md#or), rather than to write its own. The chapter is here
> so that you can see where the journey ends.

A netlist says *which* cells and *which* connections. It does not say *where*.
Physical design answers that. The textbook by Kahng, Lienig, Markov and Hu
[[KLMH]](bibliography.md#klmh) covers each step below.

## 1. Floorplan

Decide the size of the chip area, where the pins sit at the edge, and how the
power lines run. Every cell needs power, so the grid of supply wires comes first.

If the cells fill the area completely, no space is left for wires. So a part of
it, often a third or more, stays empty on purpose.

## 2. Placement

Give each cell a position in a row. Cells that are connected should be close, as a
long wire is slow. With thousands of cells there are more arrangements than atoms
in the universe, so nobody finds the best one. Good methods find one that is good
enough.

## 3. Clock tree

Every flip-flop should see the clock edge at the same moment. One wire cannot
drive thousands of flip-flops, so the clock is spread through a tree of buffers,
with branches of equal delay. The difference that remains is called **skew**.

This is why the IR has a separate type for clocks. The clock net gets a
treatment unlike that of any other.

## 4. Routing

Draw the wires, on several layers of metal, one above the other. Wires on the same
layer must not touch. Small vertical connections, **vias**, lead from one layer to
the next. It is a maze with a great many paths to find at once.

## 5. Sign-off

Now the length of every wire is known, and so the real delays. Before anything is
sent to the factory:

| Check | Question |
|---|---|
| Static timing analysis | Does every path meet its setup and hold time, in every corner? |
| DRC, *design rule check* | Can the factory make these shapes? For example, are the wires far enough apart? |
| LVS, *layout versus schematic* | Do the shapes form the circuit in the netlist? |

LVS is worth a second look. It reads the *drawing*, works out which transistors and
connections it contains, and compares that with the netlist. It is the last link
in a chain of comparisons that begins at the source text.

The result is a **GDSII** file: polygons, layer by layer.

## Why does a compiler project care?

Because each stage lives from what the ones before it kept. If the synthesis
stage had merged the clock with ordinary logic, no clock tree could be built. If
the netlist had lost the names, nobody could trace a slow path back to a line of
Verilog.

**Read more:** [[KLMH]](bibliography.md#klmh); [[OR]](bibliography.md#or).
