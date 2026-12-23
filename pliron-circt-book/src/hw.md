# Structure: the hw dialect

The `hw` dialect describes how a design is *put together*: which modules there
are, what ports they have, and how they are connected. It says nothing about
what the logic computes or when.

## Modules and instances

`hw.module` is a definition, like a blueprint. `hw.instance` is one use of it,
like a house built from the blueprint. Two instances of `counter` are two
separate counters, each with its own flip-flops.

This is an important difference from software. Calling a function twice uses the
same code twice. **Instantiating a module twice builds it twice.**

Keep these four apart, because names can deceive:

- the **module**: the blueprint;
- the **instance**: one house;
- the **port**: the front door of the blueprint;
- the **value**: what is connected to the front door of *this* house.

`hw.module_extern` declares a module whose inside is not known, a **black box**,
for example a memory block delivered by the factory. The compiler knows its
ports and no more, and must not guess the rest.

## Flat or hierarchical

The importer can keep the hierarchy, or **flatten** it: it copies the content of
every instance into the top module. A flat design is easier to optimize, since
nothing hides behind a border. A hierarchical one is easier to read, and equal
modules need to be processed only once. Flattening is the default, and
`--keep-hierarchy` is the option for the other.

## Wires with names

```text
count: i4 = reg(...)
```

The name `count` comes from an operation called `hw.wire`. It computes nothing.
Its value is its input. It exists to say "this wire is the one that the designer
called `count`".

Is it worth an operation? When a test fails, you want to look at `count` and not
at `%4711`. And the [equivalence proof](equivalence.md) finds the registers of
the source by these names. The wires are removed in the [synthesis
stage](synth.md), and not before.

## Types

The simplest type is `iN`, a word of N bits. The words are **signless**: as we
have seen, a bit pattern is neither positive nor negative until an operation
reads it.

Bundles of words have types too: **arrays** (several equal elements),
**structs** (named fields), **unions** (one storage, several readings) and
**enums** (a list of named values). They are still only bits, but the compiler
knows how they are organized.

Then there are the *resources*, which are not data at all: clocks, resets and
memories. Each type belongs to one class, and an operation says which class it
accepts. A clock cannot go into an adder. This one simple rule removes a whole
family of bugs.

The [reference page](reference/hw.md) lists all the types and operations.
