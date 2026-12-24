# Run it yourself

You need Linux (or WSL on Windows), Git, and Rust from
[rustup.rs](https://rustup.rs).

```bash
git clone https://github.com/KwachOjunga/pliron-circt.git
```

```bash
cd pliron-circt
```

The first build takes several minutes. Later ones are much quicker.

## 1. Import the counter

```bash
cargo run -p v-parser -- --format compact --reset rst --reset-kind sync v-parser/examples/counter/counter.sv
```

You should see the listing from [the importer chapter](importer.md). Leave out
`--format compact` to see the full IR.

**Try:** leave out the two reset options. The register loses its reset, and a mux
appears. The behaviour is the same.

## 2. Change it

Open `v-parser/examples/counter/counter.sv`, and try one change at a time. Guess what
the IR will look like before you run it.

- Set `WIDTH` to 8.
- Exchange the two conditions, so that `en` is tested first. Which mux is now in front
  of the register?
- Count down instead of up.
- Remove the `if (rst)` line. What is the counter's first value now?

Use `git checkout v-parser/examples/counter/counter.sv` to undo your changes.

## 3. Make a mistake

```bash
cargo run -p v-parser -- pliron-circt-book/examples/latch.sv
```

There are more in `v-parser/examples/errors/`.

## 4. See every stage

```bash
mkdir -p /tmp/stages && cargo run -p irsim --example stages -- v-parser/examples/counter/counter.sv /tmp/stages
```

This writes the import, the simulation, the AND form, the strict AIG and the AIGER file
into `/tmp/stages`. The program is `tools/irsim/examples/stages.rs`, and it is a good
place to see how the passes are called. It expects a design with the counter's ports.

## 5. Run the tests

```bash
cargo test
```

Gate G1 needs Verilator. The number of cycles can be chosen:

```bash
G1_REQUIRE_VERILATOR=1 G1_CYCLES=1000 cargo test -p irsim --test g1
```

Gate G2 needs Yosys, ABC and the cell library. This downloads about 780 MB, and needs
1.3 GB of space in `~/.cache/pliron-circt`:

```bash
make tools
```

```bash
REQUIRE_TOOLS=1 cargo test -p irsim --test g2
```

## 6. Make a chip layout

This takes the counter R1 from Verilog to a GDSII file, through every gate. It needs
Verilator, and docker or podman, and downloads several GB the first time:

```bash
make -C designs/R1 gds
```

The layout, the netlists, the reports and the proofs are then in `out/R1`. You can open
`counter.gds` in KLayout. This checks the proofs again:

```bash
make -C designs/R1 check-gds
```

## 7. Build this book

```bash
pliron-circt-book/build.sh
```

Then open `pliron-circt-book/book/index.html`. To write the listings again from the
real tools, run `pliron-circt-book/listings.sh`, which needs `make tools`.
