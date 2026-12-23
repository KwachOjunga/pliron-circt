# Proof and gate G2

Can a program *prove* that two circuits compute the same, for all inputs, without
trying them all? Yes, and in practice it is often quick.

## The miter

Take the two circuits. Connect their inputs together. Compare each pair of outputs
with an XOR, which is 1 if they differ. OR all the XORs together:

```text
            ┌───────────┐
        ┌──►│ circuit A │──┐
inputs ─┤   └───────────┘  ├─ XOR ──► "different"
        │   ┌───────────┐  │
        └──►│ circuit B │──┘
            └───────────┘
```

This construction is called a **miter**. The question "are A and B equal?" has
become "**can this one output ever be 1?**".

That is a question about a logic formula: is there a choice of inputs that makes it
true? It is known as **SAT**, the satisfiability problem. In the worst case it is
terribly hard. But SAT solvers have become remarkably good at the cases that people
really have.

There are two possible answers:

- **Yes, and here are the inputs.** You get a **counterexample**: a concrete test
  that shows the bug.
- **No.** Then there are none among all the possible inputs. The circuits are
  equal, and it is proved.

It helps greatly that the two circuits usually resemble each other inside. If the
tool first proves that some inner points are equal, the rest gets easier. Brand
described this for large synthesized designs [[Bra93]](bibliography.md#bra93), and
Kuehlmann and others combined several such methods on a graph of ANDs and inverters
[[Kue02]](bibliography.md#kue02). It is one more reason to have the AIG.

## What about registers?

Two designs with memory are equal if they give the same outputs *forever*, for any
sequence of inputs. We can cut the problem at the registers. If two designs

1. give the same outputs in the present cycle, and
2. go to matching states in the next cycle,

for **every** state and **every** input, then by induction they agree for all time.
Both points are purely combinational, so the miter works.

## Gate G2

G2 proves that the strict AIG equals the source. The source is read by **Yosys**, an
independent open synthesis tool [[Yos]](bibliography.md#yos), and the proof is done
by **ABC**. So a mistake in pliron-circt's own reader cannot hide itself.

There is a subtlety. The registers of the two sides need not correspond one to one.
In design R3, a queue, the importer creates separate registers for a memory's read
port: it has 159 register bits, and the source has 150. So G2 uses a function `h`
that takes a state of our design and gives the matching state of the source. Then it
proves, for every state `s` and every input `i`:

```text
out_source(h(s), i)  = out_ours(s, i)           same outputs now
next_source(h(s), i) = h(next_ours(s, i))       still matching afterwards
```

This is called a **refinement map**. `h` is found through the names of the wires. If
the name matching were wrong, the proof would *fail*. It could never wrongly
succeed.

All five designs pass, with the smallest networks and with the fastest. As in G1,
bugs are planted, and must be found.

## What a proof does not say

A proof is only as good as its statement. G2 does **not** show that:

- **the source is right.** If the engineer wrote the wrong thing, it is now proved
  that we built the wrong thing faithfully;
- **Yosys and ABC are free of bugs.** But a bug would have to be such that it exactly
  hides one of ours;
- **asynchronous resets act at the right moment.** An AIG has no notion of "at
  once". The gate treats them as synchronous on both sides, and checks separately
  that the same registers have one;
- **the timing is good enough.** That is a separate question, for later.

It proves this for *these five designs*, and not for every design that you may ever
compile.

Writing down what is *not* proved is as important as the proof.

## More nets under the rope

- **Unit tests** check each rule of each verifier.
- **Fuzzing** feeds random text and random numbers to the tools, to look for
  crashes and wrong results that nobody thought of.
- **Mutation testing** changes the *compiler* a little, for example `<` to `<=`,
  and looks whether any test notices. If none does, a test is missing.

## Check yourself

<details>
<summary>Why must the comparison hold for <em>every</em> state, even for states that the design can never reach?</summary>

It need not, strictly. But working out which states can be reached is hard. Proving
it for all of them is simpler and enough. The price is that the proof can fail
although the two designs behave equally in practice.

</details>

**Read more:** [[HS]](bibliography.md#hs) for the algorithms;
[[ABC]](bibliography.md#abc) for the tool.
