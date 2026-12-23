# irsim

A cycle simulator for `hw` / `comb` / `seq` IR, and gate G1.

`irsim` executes the IR itself. `comb` ops run through the same evaluators as
the constant folder (`comb::CombFn`), and `seq` ops follow their contracts in
[docs/seq_dialect.md](../../docs/seq_dialect.md). It is a library: the
[`Sim`](src/sim.rs) type.

```rust
let mut sim = Sim::new(&ctx, &modules, "top")?; // flat or with hw.instance
sim.set_u64("en", 1)?;
sim.tick()?;                                    // one clock edge
let count = sim.get("count")?;
```

## Semantic model

```text
settle:  combinational values := F(state, inputs)
tick:    state := next(state, inputs), sampled just before the edge
```

| Construct | Behaviour |
|---|---|
| `seq.compreg` | Takes its input at the edge |
| `seq.firreg` | Reset has priority. A synchronous reset is sampled at the edge. An asynchronous one acts as soon as the design settles, and its value stays after release |
| `seq.clock_gate` | The enable is sampled before the edge |
| `seq.hlmem` | `read-first`, `write-first`, or `undefined` (a read of a word written on the same edge is a don't-care). An out-of-bounds write does nothing, and an out-of-bounds read is a don't-care |
| Two writes to one word on one edge | `last-wins` stores the later op in the block. With `undefined`, the bits on which they differ are don't-cares |
| `hw.instance` | Elaborated separately for each instance. Combinational cycles through instances are detected |
| `synth.and_inv` | Each operand is inverted if its flag is set, then the result is as for `comb.and` |
| Several clocks | `tick_clock(name)` ticks one of them. State on the others holds |

Time is counted in clock edges. There are no delays, delta cycles or glitches.

### Don't-cares

The IR is 2-state, but it leaves some values open: state before its first
write, a constant marked `x_assumed`, division by zero, and the memory cases
above. The simulator picks a value and records which bits depend on the
choice ([`Word`](src/word.rs)). Another simulator may choose differently, so
those bits are never compared (see "What G1 compares" in
[docs/frontend_subset.md](../../docs/frontend_subset.md)).

The tracking is conservative: a bit reported as known never depends on a
choice. A unit test checks this for every `comb` function, over every 3-bit
input. A bit reported as unknown may in fact be determined.

### Limits

Values are integers, clocks and resets. `Sim::new` returns an error for
aggregate types, `sv` ops, external modules, and clocks that do not come from
a clock port through `seq.clock_gate`.

## Gate G1

Gate G1 checks that the import preserves behaviour ([tests/g1.rs](tests/g1.rs)).
For each reference design R1–R5:

1. Verilator runs the original RTL under the design's testbench, with random
   stimulus, and writes a trace.
2. `v-parser` imports the RTL, both flattened and with the hierarchy kept.
3. `irsim` replays the inputs on the emitted IR. Every output must match on
   every cycle.
4. The memories and `comb` ops of the flattened IR are lowered to a strict AIG
   in `synth`, once with the smallest networks and once with the fastest, and
   step 3 is repeated on the start of the trace.
5. One small change is made to the RTL, and the gate must detect it. This
   shows that the comparison can fail.

The number of output values with don't-care bits is bounded for each design,
so the gate cannot pass by skipping. Every port must be in the trace.

```bash
G1_REQUIRE_VERILATOR=1 G1_CYCLES=100000 cargo test -p irsim --test g1
```

| Variable | Meaning | Default |
|---|---|---|
| `G1_CYCLES` | Cycles per design | 10000 (CI: 100000) |
| `G1_LOWERED_CYCLES` | Cycles per design for the lowered IR | 2000 (CI: 20000) |
| `G1_SEED` | Stimulus seed | 1 |
| `G1_REQUIRE_VERILATOR` | `1`: fail if Verilator is missing, instead of skipping | unset (CI: `1`) |

R3 and R5 are imported without their declared synchronous reset, which open
decision D1 does not allow yet. The reset is then ordinary logic, with the
same behaviour.
