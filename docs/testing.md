# Testing

What checks exist, what each one catches, and how to run it locally.

| Check | Catches | Command | When |
|---|---|---|---|
| Unit and integration tests | Regressions in verifiers, folding, lowering, printing | `cargo test` | Every change |
| `pre-ci.sh` | Everything CI checks: format, clippy `-D warnings`, coverage, tests, each feature on its own | `./pre-ci.sh` | Before pushing |
| Audit ratchet | Open soundness findings (`docs/soundness_audit.md`) | `cargo test -- --ignored` | When fixing a finding |
| Reference designs | Behaviour of the corpus R1–R5 in Verilator | `make -C designs sim` | When touching `designs/` |
| **Gate G1** | An import that changes behaviour: the emitted IR of R1–R5 against Verilator, cycle by cycle ([tools/irsim](../tools/irsim/README.md)) | `G1_REQUIRE_VERILATOR=1 G1_CYCLES=100000 cargo test -p irsim --test g1` | When touching `v-parser` or `comb`/`seq` semantics; in CI |
| **Gate G2** | An import or a lowering that changes the function: ABC proves the strict AIG of R1–R5 equal to the source as Yosys reads it, for every state and input | `REQUIRE_TOOLS=1 cargo test -p irsim --test g2` (after `make tools`) | When touching `v-parser` or `synth`; in CI |
| **Gate G3** | A mapping, or a written netlist, that changes the function: the Verilog netlist of R1–R5, which Yosys reads with the cell models of sky130, is proved equal to the source, for every state and input. The other half is Mapping, below | `REQUIRE_TOOLS=1 cargo test -p irsim --test g3` (after `make tools`) | When touching `src/netlist/` or `flow/sky130_primitives.v`; in CI |
| Timing constraints | A constraint that OpenSTA ignores: it must read those of R1–R5 without any message, and find no register without a clock and no path without a constraint | `REQUIRE_TOOLS=1 REQUIRE_FLOW=1 cargo test -p irsim --test sdc` (after `make tools` and `make flow-pull`) | When touching `src/netlist/`; in CI |
| Layout | A netlist or constraints that place and route cannot use, or a change of the function on the way: OpenROAD takes each design to a GDSII file without an error or a routing violation, every path meets setup and hold at three corners, the netlist at the end is proved equal to the source, and gate G4 passes | `REQUIRE_TOOLS=1 REQUIRE_FLOW=1 cargo test -p irsim --test layout` (after `make tools` and `make flow-pull`; R5 needs `-- --ignored`) | When touching `src/netlist/` or `flow/`; in CI |
| Verification tools | A missing, changed or broken external tool | `make tools`, then `make verify-tools` | When changing `flow/`; in CI |
| Physical-design image | A missing or broken tool for place and route or signoff | `make flow-pull`, then `make flow-doctor` | When changing `flow/`; in CI |
| AIGER files | A file that ABC or Yosys reads differently: R1–R5 are exported, optimized by ABC, imported again and proved equivalent | `REQUIRE_TOOLS=1 cargo test -p irsim --test aiger` (after `make tools`) | When touching `synth`; in CI |
| Delays | A delay table read or interpolated wrongly: delay and slew of every combinational cell of `sky130_fd_sc_hd`, against OpenSTA, at 4 points in three corners | `REQUIRE_TOOLS=1 REQUIRE_FLOW=1 cargo test -p irsim --test delays` (after `make tools` and `make flow-pull`) | When touching `src/netlist/liberty/`; in CI |
| Liberty files | A cell function read wrongly: all 428 cells of `sky130_fd_sc_hd`, in three corners, against an independent evaluation of their `function` strings | `REQUIRE_TOOLS=1 cargo test -p irsim --test liberty` (after `make tools`) | When touching `src/netlist/liberty/`; in CI |
| Mapping | A wrong cell or pin, a wrong reset, or a cell that must not be used: R1–R5 become fully mapped netlists: logic by ABC, registers, constants, and buffers for a fanout of at most 16. With each cell replaced by its function, they are proved equal to the module before mapping. The Verilog netlist passes the lint of Verilator with the models of sky130, and one with a wrong pin does not | `REQUIRE_TOOLS=1 cargo test -p irsim --test map` (after `make tools`) | When touching `src/netlist/abc_bridge/` or another mapping pass in `src/netlist/`, or `verilog.rs` there; in CI |
| Cuts | A cut with a wrong function, or a time that grows faster than the graph, on the EPFL and ISCAS'85 circuits | `REQUIRE_TOOLS=1 cargo test -p irsim --test cuts` (after `make benchmarks`) | When touching `src/synth/cuts.rs`; in CI |
| Matching | A cut for which a cell is not found, or a wrong connection: 120,417 functions of the EPFL and ISCAS'85 circuits against the cells of `sky130_fd_sc_hd` | `REQUIRE_TOOLS=1 cargo test -p irsim --test matching` (after `make tools` and `make benchmarks`) | When touching `src/netlist/gate_set.rs` or `matching.rs`; in CI |
| Mapping benchmarks | A change of the graphs, the library or the measurement that moves area or delay: 31 public circuits and the logic of R1–R5 are mapped, measured and (all but one) proved equal. See [Mapping benchmarks](#mapping-benchmarks) | `REQUIRE_TOOLS=1 cargo test -p irsim --test qor` (after `make tools` and `make benchmarks`) | When touching `synth` or a mapper; in CI |
| **Fuzzing** (cargo-fuzz) | Panics and wrong results on inputs nobody wrote a test for | `scripts/fuzz.sh <target>` | Locally, before merging verifier or `eval` changes |
| **Mutation testing** (cargo-mutants) | Code whose bugs the tests would not notice | `scripts/mutants.sh` | Locally, after adding rules or tests |

Fuzzing and mutation testing run locally only. They are not part of CI or
`pre-ci.sh`.

## External tools

`scripts/setup.sh` installs everything on a new machine, and `scripts/setup.sh --check` says what is missing.
The rest of this section is about the pinned tools alone.

Gates G2 and G3 need Yosys, ABC, `eqy` and the `sky130_fd_sc_hd` cells. They
are pinned by checksum in [flow/versions.lock](../flow/versions.lock), and need
no root access:

```bash
make tools
```

```bash
make verify-tools
```

- **Size:** about 780 MiB to download, and 1.3 GB unpacked. The archives are
  deleted afterwards. A download is only needed when the lock file changes.
- **Place:** `~/.cache/pliron-circt`, or `$PLIRON_CIRCT_TOOLS`. To remove the
  tools, or versions that are no longer pinned, delete that directory.
- **Use in scripts:** source `flow/tools.sh`, which sets `YOSYS`, `ABC`, `EQY`
  and `SKY130_HD`. The tools are not put on `PATH`, because the suite also
  contains its own `verilator` and `python3`.
- **What is left out:** FPGA place and route, VHDL and waveform viewers from the
  suite, and all but the Verilog models and three corners
  (typical, slow and fast) of the cell library.
- **What the check proves:** the versions match the lock file, each equivalence
  checker accepts a correct circuit *and rejects a wrong one*, Icarus Verilog uses the delays of an SDF
  file, and every cell in
  the Liberty files has a Verilog model.

Linux on x86_64 only.

## Mapping benchmarks

```bash
make benchmarks
```

This downloads 1.5 MB of circuits, pinned by checksum in
[flow/benchmarks.lock](../flow/benchmarks.lock): the 20 of the EPFL suite, and the 11 of ISCAS'85.

`tools/irsim/tests/qor.rs` gives each circuit, and the logic of R1–R5 between the registers, to each mapper.
The table with cells, area, delay and runtime is on the page of each CI run, and in `target/qor/`.

```text
graph (AIGER) ──► mapper ──► cells (BLIF) ──► ABC, a new process ──► area and delay
      └───────────────────────────────────────────────┴──► proof that both are equal
```

- **The mappers:** `map` is ABC for delay first, and `amap` for area only, both after `dch`, which looks for other ways
  to build the logic. `amap-same` is `amap` without `dch`. `own` is [our mapper](netlist_dialect.md#the-cover).
  `own-delay` is the same mapper [for delay first](netlist_dialect.md#covering-for-delay), and `map-same` is `map`
  without `dch`.
- **The area of `own`**, as the geometric mean of the ratios (below 1 is better):

  | Suite | to `amap-same` | to `amap` | to `map` |
  |---|--:|--:|--:|
  | ISCAS'85 | 0.87 | 1.08 | 0.70 |
  | EPFL | 0.94 | 1.06 | 0.90 |
  | R1–R5 | 0.84 | 1.30 | 1.22 |

  So it chooses cells better than `amap` does for the same graph, but the structure of the graph matters more. The
  worst is R4, with 1.81 times the area of `amap`.
- **`own-delay`**, in the same way:

  | Suite | area to `map-same` | delay to `map-same` | area to `map` | delay to `map` |
  |---|--:|--:|--:|--:|
  | ISCAS'85 | 0.88 | 0.99 | 0.89 | 1.13 |
  | EPFL | 1.06 | 1.05 | 1.14 | 1.28 |
  | R1–R5 | 0.93 | 1.07 | 1.28 | 1.11 |
  | All | 0.99 | 1.03 | 1.07 | 1.21 |

  The delay is measured with the loads, which this mapper does not know. It is the worst for the arithmetic circuits:
  `log2`, `multiplier`, `sin` and R1 are 40 % slower than with `map-same`.
- **The runtime of `own`** depends on the build. For a fair number, optimise the package:
  `cargo test --config profile.dev.package.pliron-circt.opt-level=2 -p irsim --test qor`.
- **Exceptions:** `amap` and `amap-same` stop at 4,094 levels, so they cannot do `div`, `sqrt` and `hyp`. `hyp` is also the largest
  circuit: `map` runs without `dch`, and no result is proved, as each takes more than 15 minutes.
- **The delay** is that of the slowest path in ABC's `stime`: tables of the typical corner with the loads of the
  pins, but without wires. No cell is made stronger for its load, so it is only good for comparing mappers.
- **Expected values:** `tools/irsim/tests/qor.csv` has the cells, area and delay. ABC is pinned, so they only change
  with the graphs, the library or the list of excluded cells. After such a change, write the file anew with
  `UPDATE_QOR=1`, and look at the difference.
- **The runtime** is not checked, as it depends on the machine and on what else runs. `QOR_JOBS=1` runs one
  circuit at a time.
- **Not included:** ISCAS'89, as no copy with a clear licence was found, and blocks of OpenTitan.

## Physical-design tools

Place and route, timing and signoff (issue 025 onward) use a container image:
OpenROAD-flow-scripts, Magic, Netgen, and the `sky130A` PDK with only the
`sky130_fd_sc_hd` cells. It needs Docker or Podman.

```bash
make flow-pull
```

```bash
make flow-doctor
```

- **Which image:** its tag is a checksum of the files it is made from (`flow/image.sh
  name` prints it), so a checkout finds the image that belongs to it. A change that has
  not reached `main` has no published image.
- **Where it is built:** `.github/workflows/flow-image.yml` builds and checks it for each
  change, and publishes it from `main`. `make flow-build` builds it locally, which
  needs about 15 GB.
- **What is pinned:** the ORFS and Ubuntu images by digest, and Magic, Netgen and the PDK by
  checksum, all in `flow/versions.lock`. Packages from Ubuntu are not, so building again
  can give other versions of those. The published image does not change.
- **What the doctor proves:** the versions match, timing is met and violated where it
  should be in three corners, Magic and the KLayout deck of ORFS each accept a good wire
  and reject one that is too thin, and Netgen does the same for a cell.
- **No program `sta`:** OpenSTA is reached through `openroad -exit script.tcl`.
- **KLayout is only its Python module.** Rule decks in Ruby (`.lydrc`) do not run.

### From a netlist to a layout

`tools/irsim/tests/layout.rs` gives OpenROAD-flow-scripts (ORFS) our netlist and
constraints. The settings are in `flow/designs/sky130hd`: `common.mk` for what the designs share,
and `<design>/config.mk` for the rest.

- **Our netlist, not that of Yosys.** `SYNTH_NETLIST_FILES` makes the synthesis step of ORFS
  only copy the file. The test compares the copy byte for byte.
- **The result** is in `target/tmp/layout-<design>/work`, for R1 `results/sky130hd/counter/base/6_final.gds`, with
  logs and reports next to `results`. With `GDS_OUT` set, the test also makes the package of
  [gdsii_flow.md](gdsii_flow.md), which CI keeps as the artifacts `gds-*`.
- **Always from nothing.** ORFS takes the log of a step that failed as a sign that the step is
  done, so a second run can end well with the report missing. The test deletes `work` first.
- **Timing at three corners:** slow (100 °C, 1.60 V), typical (25 °C, 1.80 V) and fast (-40 °C, 1.95 V).
  `CORNERS` makes ORFS repair the paths for all of them at once. With only the typical one, R2
  misses setup by 0.92 ns at the slow corner. The test does not trust the report of ORFS: OpenSTA
  starts anew at each corner, with the cells and wires of the layout, the library of the PDK and our
  constraints. A slope or a load above the limit of a pin is an error too.
- **What the corners leave out:** the wires have one set of rules, the nominal one, and there is no
  margin for variation inside a chip. The PDK has more corners of voltage and temperature.
- **The clock** is `clock_period_ns` in `designs/R*/config.toml`: 10 ns, and 25 ns for R5. At 20 ns R5
  had 0.01 ns left at the slow corner before routing.
- **A margin for the repair.** ORFS repairs with estimated wires and stops at a slack of 0. On R5 the
  real wires cost 0.4 ns more, so its `config.mk` asks for 1 ns.
- **The size** of R2–R5 comes from their cells, which fill 45% of the rows before the buffers and
  the clock tree are added.
- **The size of R1** is set by the power grid. Its 40 cells need a core of 20 um, but the straps of
  the platform are 27 um apart, and the core has to hold some of each net.
- **The power grid** is that of the platform. The test needs a voltage drop for both nets, of less
  than 5%. OpenROAD computes it with its own estimate of the switching.
- **The pins** go where the wires are shortest. A chip that has to fit a package needs a fixed order.
- **R5** is an ignored test, because it is slow. In CI each design has a job of its own.
- **Without the image,** `FLOW_RUN` can name a program that runs its arguments with the same tools
  and variables.

### Gate G4: signoff

The layout test ends with the checks of the finished GDSII, in `target/tmp/layout-<design>/signoff`.
The code is `tools/irsim/tests/common/signoff.rs`.

| Check | Tool | Passes if | Planted fault that it must find |
|---|---|---|---|
| DRC | KLayout, with the deck of ORFS: metal layers and the grid | no violation | a wire of metal 1 that is 0.10 um wide |
| DRC | Magic, `drc(full)`: all layers | no error | the same wire |
| LVS | Magic extracts the transistors from the GDSII, Netgen compares | the circuits and the pins match | a NAND in the netlist becomes a NOR |
| Antenna | Magic | no gate with too much metal | a small gate with a plate of 59 um |
| Antenna of vias | OpenROAD | no gate with too much via | a limit of 0.001 |
| Density | Magic, with the layers of the PDK | no layer covers more than its maximum | a maximum of 1% |

- **LVS closes the chain.** The netlist of LVS comes from the database of the layout and has the
  power, the fillers and the diodes. Without those, its instances must be exactly those of the final
  netlist, which is proved equal to the source. So the drawn transistors are those of the Verilog.
- **Four cells are banned.** `a2111oi_0`, `buf_16`, `clkdlybuf4s15_1` and `clkdlybuf4s18_1` break the
  rule `licon.8a` in Magic by themselves. They are in `flow/sky130_fd_sc_hd.dont_use`, for the mapper,
  and in `common.mk`, for the buffers of OpenROAD.
- **Magic finds no error in an empty cell.** So each script stops if there is no layout to check.
- **Magic's antenna check is silent.** It prints violations only after `antennacheck debug`.
- **Two tools check the antennas.** Magic takes met3 and met4 as 0.845 um thick, and the LEF, which
  OpenROAD uses, as 0.80 um. So OpenROAD repairs with a margin of 10% (`antennas.tcl`). R5 needs it: a
  wire of 48 um had a ratio of 390 for one tool and 417 for the other, with a limit of 400.
- **Vias are checked by OpenROAD only.** Magic divides a via into tiles where wires meet it, and adds
  the whole cut for each tile, so it reports up to four times the area.
- **Density has a minimum too, which is not checked.** The PDK measures it in windows of 700 by
  700 um, and the largest design has 351 um. Fill can add metal but not remove it, so a block can only
  break the maximum for good. Filling is for the chip that contains the block.
- **What G4 does not cover:** the wires in only one RC corner, crosstalk, electromigration, and
  the rules that a foundry checks with its own tools.

### Gate-level simulation

For R1–R4 the layout test also simulates the finished layout, with the delay of each cell and each
wire. The code is `tools/irsim/tests/common/gate_sim.rs`.

1. Verilator runs the source with its own testbench and writes a trace, as for gate G1.
2. OpenSTA writes the delays of the layout as SDF, for the slow and for the fast corner.
3. Icarus Verilog replays the trace on the final netlist, with the cell models of the PDK and these
   delays. Each output must have the value of the trace in every cycle, and no cell may report a
   setup, hold, recovery, removal or pulse-width violation.

- **The ports keep to the constraints.** With a period of T, an input changes T/5 after a clock
  edge, and an output is read T/5 before the next one.
- **The planted fault is a clock that is too fast:** twice what the slowest path allows. The outputs
  must then be wrong and the cells must complain. This also proves that the delays are in use.
- **X is allowed only before a first value.** The source is simulated with 2 states and Icarus has 4.
  An output bit may be X until it is known for the first time, because a register without a reset
  has no value before its first write. After that, X is an error.
- **It is a cross-check, not a proof.** Gate G3 covers every input, and OpenSTA every path. The
  simulation covers 2,000 cycles (R4: 33,274), but shares no code with either.
- **R5 is left out.** The acceptance of issue 030 is R1–R4.
- **A limit:** an asynchronous reset that starts in the middle of the trace would show one cycle
  early, because outputs are read after the next inputs arrive. The trace of R4 has it only at the
  start.

## Fuzzing

**Requirements:** a nightly toolchain and cargo-fuzz.

```bash
cargo install cargo-fuzz
```

The fuzz targets live in `fuzz/`, a separate crate with its own workspace, so
ordinary `cargo` commands, `pre-ci.sh` and CI never build it. It reaches
internal APIs through the `fuzzing` feature of `pliron-circt`, which exposes
`pliron_circt::fuzzing` (not a stable API).

### Targets

| Target | Property |
|---|---|
| `parse_verify` | Any text that parses must verify to `Ok` or to an error, never panic. Fuzzed form of `tests/verifier_totality.rs` (audit H1). Seeds in `fuzz/seeds/parse_verify/` are printed modules using `hw`, `comb`, `seq`, `synth`, `netlist` and `sv` ops; `fuzz/dict/parse_verify.dict` holds op and type names. |
| `eval_diff` | Every `comb` evaluator matches an independent `u128` reference model for widths 1–128, including division by zero, signed overflow, shifts at or past the width, and concat/extract/replicate. Fuzzed form of `src/comb/eval_tests.rs` (audit C7, C8). |

### Running

```bash
scripts/fuzz.sh parse_verify          # 5 minutes
scripts/fuzz.sh eval_diff 60          # 60 seconds
scripts/fuzz.sh all 600               # each target for 10 minutes
```

The corpus that libFuzzer grows is kept in `fuzz/corpus/<target>/`
(git-ignored). Re-running continues from it.

### When the fuzzer finds a crash

libFuzzer saves the input to `fuzz/artifacts/<target>/crash-<hash>` and
prints the commands to reproduce and minimize it.

1. Reproduce and minimize:

   ```bash
   cargo +nightly fuzz tmin <target> fuzz/artifacts/<target>/crash-<hash>
   ```

2. Turn the minimized input into an ordinary test in `tests/`, `#[ignore]`d
   with the finding if the bug is not fixed yet (the audit-ratchet pattern).
3. Fix the bug, remove the `#[ignore]`, and keep the test as a regression
   guard.

### Known upstream issue

`fuzz/known-upstream/pliron-unicode-identifier` crashes pliron 0.18.0 itself,
not this crate. pliron's identifier parser accepts any Unicode letter, but
`Identifier::try_from` accepts only ASCII, and the parser panics on the
mismatch (`identifier.rs:195`, "Something is wrong in our Identifier
parser"). `parse_verify` skips non-ASCII input so that it keeps exercising
this crate. The file is kept so the bug can be reported to pliron, and the
filter removed once it is fixed:

```bash
cargo +nightly fuzz run parse_verify fuzz/known-upstream/pliron-unicode-identifier
```

## Mutation testing

**Requirements:** cargo-mutants.

```bash
cargo install cargo-mutants
```

cargo-mutants makes one small change at a time (for example `<` to `<=`, or a
verifier returning `Ok(())` early) and runs the tests. A change that no test
notices **survived**: the tests do not check that code.

```bash
scripts/mutants.sh src/seq/ops.rs src/hw/ops.rs   # chosen files
scripts/mutants.sh --diff                         # only what this branch changed
scripts/mutants.sh                                # everything (slow, ~800 mutants)
```

Results are in `mutants.out/` (git-ignored). `mutants.out/missed.txt` lists
the survivors. Configuration is in `.cargo/mutants.toml`: the debug SV printer
is excluded until its open findings are fixed, and timeouts allow for the
100,000-op cycle tests.

For each survivor, either:

- add a test that fails with that change, or
- if the change really makes no difference (dead or equivalent code),
  simplify the code, or mark the function `#[mutants::skip]` with a comment
  saying why.

Survivors in verifiers matter most: a surviving "return `Ok(())` early" means
a rule is never tested.

## Later work

Further fuzz targets need parts of the project that do not exist yet
(structured IR generation, the frontend, the IR simulator). They are tracked
in the issue `fuzz-structured-ir` in `issues/`.
