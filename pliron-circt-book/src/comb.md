# Logic: the comb dialect

The `comb` dialect holds the [combinational logic](combinational.md), on whole
words. Its operations are pure functions: no memory, no time, no side effects.
They mean `O = F(I)` and nothing else.

## The operations

| Group | Operations | Remarks |
|---|---|---|
| Arithmetic | `add`, `sub`, `mul`, `neg` | modulo 2<sup>N</sup> |
| Division | `divu`, `divs`, `modu`, `mods` | the last letter: unsigned or signed |
| Bit by bit | `and`, `or`, `xor`, `not` | |
| Shifts | `shl`, `shru`, `shrs` | |
| Comparison | `icmp` | with a *predicate* such as `eq`, `ult`, `slt` |
| Choice | `mux` | |
| Wiring | `concat`, `extract`, `replicate` | no gates needed |
| Whole word to bit | `any`, `all`, `parity` | OR, AND and XOR of all the bits |

## Precise meanings

"Adds two numbers" is not a specification. For every operation the project
answers the awkward questions:

**What if the sum does not fit?** It wraps, modulo 2<sup>N</sup>. In particular
the result has the same width as the inputs. If you want the carry, make the
inputs one bit wider first.

**Is it signed?** The words do not know, so the *operation* must say it. There
is one `add`, since the circuit is the same. There are `slt` (signed less than)
and `ult` (unsigned less than), since the circuits differ:

```text
4'b1011  slt  4'b0001     →  1     (-5 < 1)
4'b1011  ult  4'b0001     →  0     (11 < 1 is false)
```

`shrs` fills with copies of the sign bit, and `shru` fills with zeros:

```text
4'b1011  shrs  1   →  1101        (-5 becomes -3: it rounds down)
4'b1011  shru  1   →  0101        (11 becomes 5)
```

**What if you shift by more than the width?** Every bit has left, so the result
is 0, or all copies of the sign for `shrs`. This is worth stating, because the
C language leaves it undefined.

**What is 5 divided by 0?** *Undefined*: any result is allowed. This sounds
careless, but it is a deliberate gift to the next stage, which may choose
whichever result costs the least hardware.

## Undefined is a one-way street

A lowering may *choose* a value for something undefined. pliron-circt's divider
gives all ones for a division by zero. Doing so is called **refinement**: the
lower level is more precise than the upper one, and never contradicts it.

The other direction is forbidden. A pass must never turn something defined into
something undefined. Many celebrated compiler bugs are exactly this mistake.

## Small improvements

Because the operations are pure, some of them can be simplified immediately:

- **Constant folding:** `add 4'd2, 4'd3` is replaced by `4'd5`.
- **Identities:** `x + 0` is `x`.

The code that folds constants is also the code that the
[simulator](simulation.md) uses. So there is only one definition of `add` in the
project to get right, and an independent model checks it with random inputs.

## Check yourself

<details>
<summary>With 8-bit words, what is <code>200 + 100</code>?</summary>

300 − 256 = 44.

</details>

<details>
<summary>May the synthesis stage turn <code>x / 0</code> into 0 in one place and into all ones in another?</summary>

By the meaning of `comb` alone, yes, since any result is allowed each time.
pliron-circt always uses the same choice, because a predictable tool is easier
to test.

</details>
