# Work Plan: From First GDSII to Industrial-Scale Use

**Starting point.** The flow in [gdsii_flow_workplan.md](gdsii_flow_workplan.md)
works: small, flat, single-clock designs go from Verilog through `synth` and
`netlist` to DRC- and LVS-clean GDSII on sky130, and each stage is checked for
equivalence.

**Target.** Teams can use this project as the **RTL-to-netlist layer of a
production ASIC flow**, either in front of OpenROAD or in front of commercial
place-and-route (Innovus, Fusion Compiler). That requires:
- multi-million-gate designs;
- multiple clocks and power domains;
- foundry PDKs (advanced nodes included);
- DFT;
- signoff-grade evidence that every transformation is correct.

**Principle.** In this architecture the project owns everything from Verilog to
the mapped netlist. Industrial readiness is mostly about making **those
layers** complete, fast and provably correct. Physical implementation and
signoff stay with dedicated tools, and we make the handoff to them complete and
lossless.

---

## Phase structure

| Phase | Theme | Indicative duration | Depends on |
|---|---|---|---|
| P1 | Semantic completeness of the core IR | months 1–3 | first flow |
| P2 | Frontend coverage of real-world RTL | months 1–4 (∥ P1) | P1 types |
| P3 | Hierarchy, scale and performance | months 3–6 | P1, P2 |
| P4 | Synthesis quality of results (QoR) | months 3–9 | P1; ABC as the baseline |
| P5 | Multi-clock: CDC/RDC and constraint flow | months 4–7 | P1 clock identity |
| P6 | DFT | months 6–9 | `netlist` |
| P7 | Low power: UPF, power domains | months 7–10 | P3, P5 |
| P8 | Industrial handoff and interoperability | months 5–10 | `netlist` |
| P9 | Assurance and qualification | continuous; formal gate at month 10 | everything |
| P10 | Productization: releases, support, documentation | months 9–12+ | everything |

Durations assume a team of 4–6 engineers. Owning technology mapping is a
separate track, in
[technology_mapping_workplan.md](technology_mapping_workplan.md), that feeds P4.

---

## P1: Semantic completeness of the core IR

These items close the semantic-contract gaps in the audit's medium findings.
Each one is a dialect design decision, documented in the AGENTS.md format
before it is implemented.

| ID | Work item | Audit | Exit criterion |
|---|---|---|---|
| P1-1 | **Clock identity.** Parameterize `!seq.clock` by a domain symbol (`!seq.clock<@domain>`); derived clocks (`seq.clock_div`, `seq.clock_mux`, gates) declare their relationship; edge polarity on register ops | M4 | Two domains are type-distinct; mixing them without a sync primitive is flagged |
| P1-2 | **Reset model.** Reset domains; sync and async; polarity; release synchronizers as explicit ops; reset value constness | M5 | RDC analysis can enumerate reset domains |
| P1-3 | **Register completeness.** Enable, initial value (FPGA/sim only, rejected for ASIC), clock-enable versus clock-gate distinction | M5 | Every Verilog register idiom imports without being turned into muxes and feedback |
| P1-4 | **Memory model.** Multi-port, byte enables, read-during-write and write-write conflict policies, read latency, initial contents, out-of-bounds semantics | C6, C10, M5, M6 | Memory compiler handoff (P8-4) is lossless |
| P1-5 | **Aggregates.** Packed structs, unions, arrays, enums with verified layout (`hw.int` unification) | M1, M2, M14 | SV packed types round-trip with a bit-exact layout |
| P1-6 | **Parameters as IR.** Typed, evaluated parameter expressions; parametric modules kept until specialization | M9 | A parametric module is specialized N times without re-importing |
| P1-7 | **Latches** as an explicit, verified op with a level-sensitive contract | — | Latch-based designs import; timing analysis sees them |
| P1-8 | **Tri-state and `inout`** at IO boundaries only (pads), with a verified single active driver | M9 | IO rings import |
| P1-9 | **X/Z policy per layer**, documented and enforced, with optimization passes tagged as 2-state-only | — | Every optimization's validity under 4-state semantics is documented |
| P1-10 | **Interfaces.** Implement `CombinationalInterface`, `StateBoundaryInterface`, `ClockedInterface` and `TypeClassInterface`, and remove all string dispatch | C1, H6, H8 | `grep 'format!("{dialect}' src` returns nothing |

## P2: Frontend coverage

| ID | Work item | Exit criterion |
|---|---|---|
| P2-1 | Full synthesizable SV-2017: interfaces and modports, packages, typedefs, functions and tasks (inlined), `unique`/`priority case`, `generate`, `localparam`, `$clog2` and constant system functions | sv-tests (the synthesizable subset) ≥ 95 % |
| P2-2 | Simulation constructs (`initial`, `#delay`, `$display`): import into a separate, non-synthesizable `sim` dialect, *never* silently dropped | Synthesis rejects them with the source location |
| P2-3 | VHDL-2008 frontend (through GHDL or an in-house parser) into the same core dialects | A mixed-language design imports |
| P2-4 | Source provenance: every op carries a source location and a hierarchical instance path through to the netlist | Timing reports link back to the RTL line |
| P2-5 | Diagnostics on par with commercial lint: unused, undriven, multi-driven, width mismatch, latch inferred, CDC hints | Clean on OpenTitan with documented waivers |
| P2-6 | Real-design corpus: Ibex, CVA6, OpenTitan (earlgrey top), Rocket/BOOM (from Chisel-emitted Verilog), a NoC and a DSP block | All import, pass G1 co-simulation, pass G2 equivalence |

## P3: Hierarchy, scale and performance

| ID | Work item | Exit criterion |
|---|---|---|
| P3-1 | Keep hierarchy through every layer, with per-module passes; flattening becomes an explicit, selective pass | CVA6 synthesizes hierarchically |
| P3-2 | Parallel per-module pass execution (pliron context partitioning, or one context per module with a symbol-table merge) | Near-linear speedup on 16 cores |
| P3-3 | Memory-efficient IR for bit-level graphs (compact AIG storage alongside the pliron ops, or a specialized arena) | 10 M AIG nodes in under 8 GB |
| P3-4 | Incremental compilation: hash each module and its options, reuse unchanged results | A one-module edit rebuilds in seconds |
| P3-5 | Algorithmic complexity audit: every pass is O(n log n) or better, and recursion is removed | Audit finding H4 closed; benchmarks published |
| P3-6 | Benchmarks: runtime and peak memory on the corpus, tracked in CI | Tracked with regression alarms |

**Targets:** 5 M-gate design from RTL to netlist in under 2 hours on one
32-core machine; peak memory under 64 GB.

## P4: Synthesis QoR

| ID | Work item | Exit criterion |
|---|---|---|
| P4-1 | Word-level optimizations before bit-blasting: constant propagation, CSE, mux and shift simplification, comparator sharing, dead-logic removal, resource sharing | Measurable cell-count reduction on R2/R5 |
| P4-2 | Datapath synthesis: timing-driven choice of adder and multiplier architecture, carry-save trees for multi-operand adds, constant multipliers using CSD | Within 5 % of commercial synthesis on DSP blocks |
| P4-3 | FSM extraction and re-encoding (one-hot, binary, Gray) | FSMs detected in the corpus |
| P4-4 | AIG optimization in-house: balance, rewrite, refactor, resubstitution, SAT sweeping (FRAIG), structural choices | Matches ABC `resyn2` within 3 % on EPFL benchmarks |
| P4-5 | Technology mapping in-house (separate track) | See [technology_mapping_workplan.md](technology_mapping_workplan.md) |
| P4-6 | Retiming and register balancing (sequential, reset-aware), proven by sequential equivalence | Tested on pipelined multipliers |
| P4-7 | Physically aware synthesis: wire-load or placement-estimate-driven mapping and buffering | Fewer timing-closure iterations in P&R |
| P4-8 | A QoR dashboard: area, WNS/TNS and power against Yosys+ABC and (where licensed) commercial synthesis, per design and per commit | Published per release |

## P5: Multi-clock, CDC/RDC and constraints

| ID | Work item | Exit criterion |
|---|---|---|
| P5-1 | Static CDC analysis on `seq` clock domains: unsynchronized crossings, reconvergence, multi-bit crossings without a gray code or handshake | Matches a reference CDC tool's findings on the corpus |
| P5-2 | Synchronizer primitives (`seq.sync_2ff`, async FIFO, handshake) with protected mapping (`dont_touch`, special flops) | Synchronizers survive optimization |
| P5-3 | RDC analysis on reset domains | Reports reset-ordering hazards |
| P5-4 | SDC as a first-class input: read user SDC, map it onto IR objects, carry it through renaming, write updated SDC with the netlist | Constraints remain correct after optimization renames objects |
| P5-5 | Multi-mode, multi-corner constraint sets | Function and test modes are both handed off |

## P6: Design for test (DFT)

| ID | Work item | Exit criterion |
|---|---|---|
| P6-1 | Scan insertion at `netlist` level: scan flop substitution, chain stitching, scan enable and test clock handling, lock-up latches between domains | Chains verified by simulation |
| P6-2 | Test-mode constraints and DFT rule checks (uncontrollable clocks or resets, combinational feedback) | DRC report on par with commercial DFT checks |
| P6-3 | ATPG handoff: write STIL/CTL netlist views for commercial ATPG, or integrate an open ATPG (for example Fault/Atalanta) | ≥ 98 % stuck-at coverage on the corpus |
| P6-4 | Memory BIST insertion for macro memories | BIST passes in simulation |
| P6-5 | JTAG / IEEE 1149.1 TAP and IEEE 1687 (IJTAG) network generation | Boundary scan verified |

## P7: Low power

| ID | Work item | Exit criterion |
|---|---|---|
| P7-1 | UPF 2.x/3.x input: power domains, supply nets, isolation, retention and level-shifter strategies, mapped onto IR hierarchy | UPF reads and maps without loss |
| P7-2 | Power-aware `netlist`: explicit supply pins on cells when required; isolation, retention and level-shifter cell insertion | Power-aware equivalence passes |
| P7-3 | Automatic clock gating (enable inference → ICG cells), with equivalence checking | Measurable dynamic-power reduction |
| P7-4 | Power estimation hooks (switching activity from SAIF/VCD) | Correlates within 10 % of the P&R power report |

## P8: Industrial handoff and interoperability

| ID | Work item | Exit criterion |
|---|---|---|
| P8-1 | Full Liberty support: NLDM/CCS tables, multiple corners, `dont_use`, `pg_pin`s, timing arcs (needed by P4 timing-driven mapping) | Every cell of a commercial foundry library loads |
| P8-2 | LEF/DEF read and write, and direct OpenDB integration | Placement hints round-trip |
| P8-3 | Netlist output accepted by Innovus, Fusion Compiler and OpenROAD (Verilog netlist + SDC + UPF), with an import script per tool | Clean import, no warnings, in each tool |
| P8-4 | Memory compiler integration: generate macro configurations from `seq.hlmem` (ports, width, depth, mux factor) and consume the compiler's Liberty/LEF/Verilog views | An SRAM macro flows through to GDSII |
| P8-5 | ECO flow: compute a minimal netlist delta from an RTL change; keep instance names stable | A functional ECO touches only the affected cells |
| P8-6 | Formal equivalence handoff: write mapping and naming files (SVF-like) so commercial LEC (Conformal, Formality) can check our netlist against the RTL | Commercial LEC passes with no unmapped points |

## P9: Assurance and qualification (continuous)

This phase turns "it works on our tests" into "a customer can sign off with it".

| ID | Work item | Exit criterion |
|---|---|---|
| P9-1 | Equivalence at every pass boundary in CI (G1–G3 from the first flow), extended to sequential equivalence for retiming | 100 % of corpus designs proven at every release |
| P9-2 | Rewrite soundness: an SMT proof (Alive2-style) of each canonicalization and fold, in CI | Every rewrite has a proof |
| P9-3 | Fuzzing: random RTL (for example Verismith-style generators) through the whole flow, with an equivalence oracle; fuzzing the parser and the verifiers | 24/7 fuzzing; zero open crash bugs at release |
| P9-4 | Mutation testing and coverage on the core crates | ≥ 90 % line coverage; mutation score tracked |
| P9-5 | Regression farm: the corpus plus customer-like designs (anonymized) at every corner | Nightly; release blocked on regressions |
| P9-6 | Tool qualification evidence (for safety-critical users): ISO 26262 tool confidence level analysis, a safety manual, known-issue list | TCL documentation package |
| P9-7 | Security: supply-chain controls (`cargo-deny`, reproducible builds, SBOM, signed releases); untrusted-RTL hardening (C9, H10 classes) | Reproducible bit-identical releases |
| P9-8 | Silicon correlation: tape out test chips on an MPW shuttle at each major release; measure against simulation | First silicon validates the flow end to end |

## P10: Productization

| ID | Work item | Exit criterion |
|---|---|---|
| P10-1 | A stable, versioned IR and textual format, with deprecation policy and migration tools | Semantic versioning; one-release deprecations |
| P10-2 | A CLI and a scripting API (Tcl compatibility is expected by the industry; Python bindings are a bonus) | Drop-in steps for existing flows |
| P10-3 | Documentation at all three levels of AGENTS.md §35 for every dialect, plus user guides | The documentation review checklist is complete |
| P10-4 | Release engineering: LTS branches, support SLAs, bug tracker triage | First LTS release |
| P10-5 | PDK enablement kits: sky130, gf180, IHP open; foundry PDKs under NDA through partner programs | ≥ 1 commercial node qualified |

---

## Industrial readiness checklist (the release gate)

- [ ] A 5 M-gate design from RTL to netlist within the P3 targets.
- [ ] QoR within 5 % of commercial synthesis on the corpus (area at equal timing).
- [ ] Commercial LEC passes RTL against our netlist, with no unmapped points.
- [ ] CDC/RDC analysis is clean on multi-clock corpus designs.
- [ ] Scan insertion and ATPG achieve ≥ 98 % stuck-at coverage.
- [ ] UPF power-aware flow is equivalent and passes power-aware simulation.
- [ ] Clean handoff into at least one commercial P&R tool and OpenROAD.
- [ ] Test silicon from at least one shuttle works.
- [ ] Every open audit finding is closed or waived, and every waiver is documented.
