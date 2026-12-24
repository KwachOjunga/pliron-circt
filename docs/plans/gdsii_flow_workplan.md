# Work Plan: Verilog → pliron-circt → GDSII (first working flow)

**Goal.** In 15 working days, take small synthesizable Verilog designs
through this project's layers (`sv` → `hw`/`comb`/`seq` → `synth` →
`netlist`) and through OpenROAD to a GDSII that is **DRC-clean, LVS-clean,
meets timing at every corner, and is formally equivalent to the source
Verilog**.

**Scope of "working".** The bar is an open-PDK MPW shuttle. It is not
industrial signoff. Scaling to industrial use is covered in
[industrial_scale_workplan.md](industrial_scale_workplan.md), and replacing ABC
with our own mapper in
[technology_mapping_workplan.md](technology_mapping_workplan.md).

**Key decision: technology mapping is delegated to ABC for this plan.**
This project produces the AIG, ABC maps it against Liberty, and the result is
imported back into `netlist`. Register mapping is done in this project, because
it depends on the `seq` reset semantics that AIGER cannot carry.

---

## 0. Assumptions

| Item | Assumption |
|---|---|
| Staffing | 2 engineers. Workstreams marked ∥ can run in parallel. With 1 engineer, expect about 5 weeks. |
| PDK | **sky130 (`sky130_fd_sc_hd`)**: the most mature open flow and the most public reference designs. gf180mcu or IHP SG13G2 are fallbacks. |
| Physical flow | OpenROAD-flow-scripts (ORFS), with the release pinned in `flow/versions.lock`. |
| External tools | Yosys (reading the source and `eqy` only, **not** for synthesis), ABC, Verilator, OpenSTA (in ORFS), KLayout, Magic, Netgen. |
| Input subset | Verilog-2005 / SV-2017 synthesizable subset, listed in task F-1. |
| Designs | Flat or lightly hierarchical (hierarchy is flattened at import in v1), one clock, sync or async reset, ≤ 20 k cells. |

## 1. Reference designs (the acceptance corpus)

| ID | Design | Exercises | Size |
|---|---|---|---|
| R1 | 8-bit counter with sync reset and enable | registers, reset priority, adder | ~50 cells |
| R2 | 16-bit ALU (add, sub, and, or, xor, shifts, compare) | every `comb` lowering | ~1 k cells |
| R3 | 16×8 synchronous FIFO (flop memory) | memory → flops, read-during-write policy | ~2 k cells |
| R4 | UART TX/RX with an FSM | case-to-mux, FSM, async reset | ~1 k cells |
| R5 | A small open RV32 datapath (for example the PicoRV32 ALU and register file), or an equivalent | realistic mix, parameters, generate | ~10–20 k cells |

Every design runs through every gate in section 4 in CI.

---

## 2. Workstreams and tasks

The **ID** is used in commits and in the CI job names. The **Day** column is
the planned finish day (out of 15).

### I: Infrastructure (days 1–2, ∥ with everything)

| ID | Task | Deliverable | Acceptance | Day |
|---|---|---|---|---|
| I-1 | Pin the toolchain: ORFS, sky130 PDK, Yosys, ABC, Verilator, KLayout, Magic, Netgen | `flow/versions.lock`, a container image | `make flow-doctor` shows every tool at its pinned version | 1 |
| I-2 | Set up the reference corpus R1–R5 with testbenches | `designs/R*/{rtl,tb,golden}` | Each design simulates in Verilator with its testbench | 2 |
| I-3 | Add the CI pipeline skeleton (one job per gate in section 4) | `.github/workflows/flow.yml` | Jobs exist and are marked expected-fail | 2 |
| I-4 | Add a feature-matrix build job (audit finding M11) and gate `test_support` with `#[cfg(test)]` (audit finding M17) | CI job | Every `--features` combination builds | 2 |

### C: Core soundness (days 1–5)

These are the audit findings that matter on the **downward** path. Printer-only
findings (C2, C3, C9, C11, H10, M13) are **not** on this list.

| ID | Task | Audit | Acceptance | Day |
|---|---|---|---|---|
| C-1 | Make verifiers total and panic-free: missing attributes, `checked_*` arithmetic, no `to_u64` truncation | H1, H2, H9 | `verifier_totality` ratchet is empty; the H2 and H9 tests pass | 3 |
| C-2 | Add a type-classification interface (data / clock / reset / storage) and enforce it in `bitcast`, `slice`, `union_*`, `constant`, `mux`, `wire`, aggregates and registers | H5, H8, H12 | The H5, H8 and H12 tests pass | 4 |
| C-3 | Give `hw.module` an output signature (use `hw.module_type`); check `hw.output` against it, add `HasParent`, check `hw.instance` types; reject duplicate symbols and recursion | M3 | The M3 test passes; new instance-type tests pass | 4 |
| C-4 | Make combinational-cycle detection an interface-based module verifier, and make it iterative | H6, H4 | The H6 test passes; a 100 k-deep chain does not overflow the stack | 5 |
| C-5 | Fix the folds: build bits directly; clamp shifts | C7, C8 | `eval_tests` ignored tests pass | 3 |
| C-6 | Make `validate_module` call `verify_op` and recurse | H3 | The H3 test passes | 2 |
| C-7 | Make `seq.firreg` require a constant reset value for async reset; check memory address width against depth | M5 | New verifier tests | 5 |

### F: Frontend import, Verilog → core (days 2–8)

| ID | Task | Deliverable | Acceptance | Day |
|---|---|---|---|---|
| F-1 | Write the supported-subset spec: modules, ports, parameters (elaborated), `assign`, `always_comb` / `always @*`, `always_ff` / `always @(posedge clk [or edge rst])`, `if`/`case`/`casez`, `generate for/if`, packed vectors, simple memories (`reg [w] m [d]`) | `docs/frontend_subset.md` | Reviewed; every construct outside it gives a clear error | 2 |
| F-2 | Choose the parser: audit and use `v-parser`, **or** use slang (C++, mature) through a JSON/AST bridge. Decide by day 3. | decision record | R1–R5 parse with no errors | 3 |
| F-3 | Elaboration: resolve parameters, unroll generates, flatten hierarchy (v1), keep instance paths as `origin` locations | an elaboration pass | R5 elaborates; every parameter is a constant | 6 |
| F-4 | Process lowering: blocking/nonblocking semantics → SSA. `always_comb` → `comb` mux trees; `always_ff` → `seq.firreg` / `compreg` with the reset priority extracted; latch inference → error | a process-lowering pass | R1–R4 lower; an inferred latch gives an error naming the variable | 7 |
| F-5 | Apply the 4-state → 2-state import policy ([synth_dialect.md](../synth_dialect.md), "Relationship to 4-state logic") | pass and doc | `x` constants become 0 with `x_assumed`; `===` is rejected | 6 |
| F-6 | Memory import: `reg [w] m [d]` with clocked writes → `seq.hlmem` with an explicit read-during-write and write-conflict policy | pass | R3 imports with `read_during_write` set correctly | 7 |
| F-7 | **Gate G1** (RTL equivalence): simulate the imported core IR (through `comb::eval` plus a cycle stepper) against Verilator on the original source, with random stimulus and 10⁵ cycles per design | `tools/irsim`, a CI job | R1–R5 traces are identical | 8 |

### S: Synth lowering (days 5–10, ∥ with F after day 5)

| ID | Task | Deliverable | Acceptance | Day |
|---|---|---|---|---|
| S-1 | Implement the `synth` dialect: `and_inv`, verifiers, the form checks (`is_synth_form`, `is_bit_blasted`, `is_strict_aig`) | `src/synth/` | Verifier unit tests; totality ratchet entry | 6 |
| S-2 | Lower `comb` → `synth` for every op (table in [synth_dialect.md](../synth_dialect.md)); adders ripple-carry and Kogge-Stone; multipliers array and Wallace | a lowering pass | For every op and widths 1..64: exhaustive (w ≤ 8) or random (w > 8) checks against `comb::eval` | 8 |
| S-3 | Lower memories: `seq.hlmem` → flops (write decode, read mux, policy implemented), or → an SRAM macro instance (sky130 SRAM macro / OpenRAM) | a pass | R3 through flops matches simulation; a macro path stub exists | 9 |
| S-4 | Bit-blasting and the strict-AIG pass; structural hashing; constant propagation | a pass | Idempotent; `verify_op` stays clean | 8 |
| S-5 | AIGER writer and reader (binary `aig`, with latches and initial values for checking) | `src/synth/aiger.rs` | AIGER round trip gives the same structure | 9 |
| S-6 | **Gate G2** (synth equivalence): ABC `cec` (or Yosys `eqy`) between the source Verilog (read by Yosys) and our `synth` AIGER, with registers matched | CI job | R1–R5 prove equivalent | 10 |

### M/N: Mapping and netlist (days 8–12)

| ID | Task | Deliverable | Acceptance | Day |
|---|---|---|---|---|
| N-1 | Implement the `netlist` dialect: `library`, `cell_def`, `cell`, `tie`, `yield`; verifiers | `src/netlist/` | Unit tests | 9 |
| N-2 | Liberty reader (subset: cells, pins, direction, `function`, `ff` groups, `area`, `dont_use`) → `cell_def` with function regions | `src/netlist/liberty.rs` | Every `sky130_fd_sc_hd` cell loads; the functions match an independent truth-table check | 10 |
| M-1 | Combinational mapping through ABC: write the AIG (with registers cut into pseudo-inputs and pseudo-outputs) → `abc -c "read_lib …; strash; dch; map; topo; write_blif"` → read the BLIF back into `netlist.cell`s | `src/netlist/abc_bridge.rs` | R1–R5 map; no `dont_use` cells | 11 |
| M-2 | Register mapping (our own): `seq.firreg` / `compreg` → flop cells by (edge, reset kind, polarity); sync reset → a mux before a plain DFF; negative-polarity reset → choose `dfrtp`-style cells or insert an inverter | a pass | Every register in R1–R5 maps to a cell with the same reset behaviour | 11 |
| M-3 | Tie cells, constant outputs, buffering on high-fanout nets (simple: buffer when fanout exceeds N) | a pass | Fully-mapped check passes | 11 |
| N-3 | Gate-level Verilog emitter (named ports, escaped identifiers, buses only at the ports) | `src/netlist/emit.rs` | Output passes `verilator --lint-only` with the sky130 cell models | 11 |
| N-4 | **Gate G3** (mapping equivalence): expand the netlist back to `synth` through the cell functions, then run `cec` against the pre-mapping AIG; *and* run Yosys `eqy` on the source Verilog against the emitted netlist using the sky130 cell models | CI job | R1–R5 prove equivalent | 12 |

### P: Physical flow (days 10–15)

| ID | Task | Deliverable | Acceptance | Day |
|---|---|---|---|---|
| P-1 | SDC generation from `seq`: create one clock per `!seq.clock` port (period from a design config), input and output delays, `set_false_path` on async reset | `src/netlist/sdc.rs` | OpenSTA reads it with no warnings | 11 |
| P-2 | ORFS integration: the design config takes *our* netlist and skips the Yosys synthesis step (`SYNTH_NETLIST_FILES`, or the equivalent hook in the pinned ORFS version) | `flow/designs/sky130hd/R*/config.mk` | ORFS runs from floorplan to final on R1 | 12 |
| P-3 | Floorplan and PDN defaults (utilization 40–50 %, aspect 1, IO placement) | config | R1–R4 route with no DRC errors | 13 |
| P-4 | Timing closure: run placement, CTS and routing with repair; tune the clock period per design | reports | WNS ≥ 0 and hold slack ≥ 0 at every sky130 corner for R1–R4; R5 at a relaxed period | 14 |
| P-5 | **Gate G4** (signoff): KLayout and Magic DRC, Netgen LVS (the final GDS against our netlist), antenna, density | CI job | 0 DRC, LVS clean, 0 antenna violations for R1–R5 | 15 |
| P-6 | Gate-level simulation with SDF back-annotation, in 2-state mode, against the RTL testbench | CI job | Traces match RTL for R1–R4 | 15 |
| P-7 | Package the GDSII, netlist, SDC, reports and the equivalence proofs per design | `out/R*/` | Reproducible from one command | 15 |

---

## 3. Schedule (2 engineers)

```text
Day        1  2  3  4  5  6  7  8  9 10 11 12 13 14 15
Eng A  I/C ████████████  F ████████████████            P ███████████
Eng B  C   ██████  S ████████████████  N/M █████████   P ██████
Gates                      G1─┘      G2─┘     G3─┘          G4─┘
```

The critical path is **F-2 → F-4 → G1 → S-2 → G2 → M-1 → G3 → P-4 → G4**. The
parser decision (F-2) on day 3 is the biggest single risk. If `v-parser`
cannot parse R5 by then, switch to slang immediately.

## 4. Gates (each runs in CI on R1–R5)

| Gate | What is proven | Tool | Blocks |
|---|---|---|---|
| G0 | IR verifies at every pass boundary | `verify_op` after each pass | everything |
| G1 | Imported IR behaves like the source | random co-simulation with Verilator | synth work on that design |
| G2 | `synth` equals the source | ABC `cec` / `eqy` | mapping |
| G3 | Mapped netlist equals `synth` and the source | internal expansion + `cec`; `eqy` with cell models | physical |
| G4 | Layout is manufacturable and matches the netlist | DRC, LVS, antenna, timing analysis | release |

A design only advances to the next stage once it has passed the previous gate.

## 5. Risk register

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| `v-parser` coverage is too low | high | critical path | Decide on day 3; slang fallback |
| ORFS has no clean hook for an external netlist | medium | days lost | Use ORFS's netlist-input option; if missing, a small patch to its synthesis step that copies our netlist |
| Async-reset flop polarity does not match the available cells | medium | wrong reset | M-2 inserts an inverter; G3 catches mismatches |
| Hold violations after CTS | medium | G4 | ORFS hold repair; relax the period on R5 |
| Equivalence check does not finish on R5 (multipliers) | medium | G2/G3 | Cut points at registers; use `dch` / `&cec`; check the multiplier separately |
| 4-state differences in gate-level simulation | medium | false failures | 2-state simulation mode; `x_assumed` reports |
| SRAM macro integration | high | R3 large variant | v1 uses flop memories only; macros are a stretch goal |

## 6. Definition of done

- [ ] R1–R5 pass G0–G4 in CI from a clean checkout, with one command per design.
- [x] Every equivalence proof is stored as an artifact next to its GDSII.
- [x] `docs/frontend_subset.md` lists the supported and rejected constructs.
- [x] Every audit finding on the downward path (C-1 … C-7) has its test passing,
      not ignored.
- [x] The known limitations are written up: flat hierarchy, one clock, no
      latches, flop memories, ABC mapping. See [gdsii_flow.md](../gdsii_flow.md).
