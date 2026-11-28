# Work Plan: Owning Technology Mapping

**Goal.** Replace the ABC bridge (task M-1 in
[gdsii_flow_workplan.md](gdsii_flow_workplan.md)) with an in-house technology
mapper. It takes strict-AIG `synth` form ([synth_dialect.md](../synth_dialect.md))
and a Liberty library, and produces a fully mapped `netlist`
([netlist_dialect.md](../netlist_dialect.md)). The target is quality equal to
or better than ABC on area and delay, at comparable runtime.

**Why own it.** Mapping is where the logical design meets the technology. Owning
it lets the mapper use information that AIGER/BLIF handoff throws away:
- register reset styles and clock domains;
- hierarchy and instance identity, for ECOs;
- timing constraints from SDC;
- physical estimates;
- protected structures (synchronizers, `dont_touch`).

It also removes a C-based dependency from the critical path, and makes every
mapping decision checkable inside the project.

**Strategy.** Keep ABC as the **oracle and fallback** throughout. Every
milestone is measured against ABC on the same input, and the ABC path stays
selectable until the in-house mapper is better on the whole corpus.

---

## Background: the mapping problem in four stages

```text
Liberty ─► cell library model ─► matchable gate set (functions, NPN classes)
                                         │
strict AIG ─► subject-graph prep ─► cut enumeration ─► Boolean matching ─► cover selection
                 (balance, choices)   (k-feasible cuts)  (cut fn ≡ cell fn)   (delay, then area recovery)
                                                                                    │
                                              netlist ◄─ sizing / buffering ◄─ cover
```

The design follows the cut-based approach of ABC's `map`, `amap` and `&nf`
(Mishchenko et al., "Combinational and sequential mapping with priority cuts",
ICCAD 2007, and the follow-up area-recovery papers). Read those papers first.
They are the specification of the baseline we must match.

---

## Phases

| Phase | Deliverable | Duration (1–2 engineers) |
|---|---|---|
| T0 | Infrastructure: library model, benchmarks, oracle harness | 3 weeks |
| T1 | Area-oriented mapper with cuts and Boolean matching | 5 weeks |
| T2 | Delay-oriented mapping and area recovery | 5 weeks |
| T3 | Load-dependent timing: NLDM, sizing, buffering | 6 weeks |
| T4 | Sequential and special cells | 4 weeks |
| T5 | Choices, multi-output cells and QoR push | 6 weeks |
| T6 | Timing-driven integration with STA and P&R | 6 weeks |
| T7 | Production hardening and ABC retirement | 4 weeks |

That is about 9 months in total. T1–T2 alone give a mapper usable on open PDKs.

---

## T0: Infrastructure

| ID | Task | Acceptance |
|---|---|---|
| T0-1 | **Liberty model, extended from N-2.** Pins, `function` parsed into truth tables (up to 6 inputs as `u64`; wider as bit-vectors), `area`, `dont_use`, `ff`/`latch` groups, per-arc timing tables (NLDM `cell_rise`, `cell_fall`, `rise_transition`, `fall_transition`), pin `capacitance` | All `sky130_fd_sc_hd`, `gf180mcu` and IHP cells load; truth tables match an independent evaluation of the function strings |
| T0-2 | **Truth-table library.** A `TruthTable` type (k ≤ 16): AND, OR, NOT, cofactors, support, swap and flip of variables, NPN canonical form (exact for k ≤ 6, using a precomputed table or a fast canonicalization algorithm) | Exhaustive tests for k ≤ 4, random tests for k ≤ 6; agrees with ABC's NPN class counts (222 classes for k = 4) |
| T0-3 | **Gate-set preprocessing.** For each combinational cell, compute its NPN class and permutation and build the hash map `npn_class → [(cell, pin permutation, input/output phase)]`. Add *supergates* (small compositions of cells, ABC `super`) as a later option | Every library cell is reachable by its own NPN class |
| T0-4 | **Benchmarks.** EPFL combinational suite (arithmetic and random-control), ISCAS'85/'89, the corpus R1–R5, plus 3 OpenTitan blocks | A script reports area, delay (unit delay and library delay), cell count and runtime |
| T0-5 | **Oracle harness.** For each benchmark: (a) ABC `strash; dch; map; topo; stime -p`, (b) our mapper; `cec` our netlist against the input AIG; compare the QoR | One table per commit in CI |
| T0-6 | **AIG view for mapping.** A compact, index-based AIG extracted from `synth` (node array, fanin literals, fanout counts, levels), with a stable mapping back to `synth` values | 10 M nodes extracted in under 5 s |

## T1: Area-oriented mapper

| ID | Task | Acceptance |
|---|---|---|
| T1-1 | **k-feasible cut enumeration** (k = 4..6) bottom-up, merging fanin cuts, with dominance pruning | Cut sets match a brute-force reference on small graphs |
| T1-2 | **Priority cuts:** keep only the best C cuts per node (C = 8..20), ranked by the current cost | Memory bounded; runtime linear in node count |
| T1-3 | **Cut functions:** compute each cut's truth table incrementally from its fanins | Matches simulation of the cone |
| T1-4 | **Boolean matching:** NPN-canonicalize the cut function, look up the gate set, record the match with its permutation and phases; inverters come from the library's INV cells or from phase assignment | Every cut whose function is in the library is matched |
| T1-5 | **Cover selection, area flow:** a forward pass picks the best match per node by area flow (area divided over fanout); a backward pass selects the cover from the outputs | ≤ 10 % worse area than ABC `amap` on EPFL |
| T1-6 | **Exact local area recovery:** recompute the cover using referenced-area (ABC "exact area") for 1–2 iterations | ≤ 3 % worse area than ABC `amap` |
| T1-7 | **Phase assignment:** minimize the number of inverters by choosing which polarity of each signal to implement | Inverter count no higher than ABC's |
| T1-8 | **Netlist construction:** build `netlist.cell` ops from the cover, with `instance` names derived from `origin`; ties for constants | Passes the fully-mapped check; **G3 equivalence passes** |

**Milestone T1.** The in-house mapper replaces ABC for area-driven runs on R1–R5,
with G3 passing and area within 3 % of ABC.

## T2: Delay-oriented mapping

| ID | Task | Acceptance |
|---|---|---|
| T2-1 | **Unit and load-independent delay:** each cell gets a fixed delay per input pin (from the Liberty tables at a nominal load and slew); compute arrival times through the cover | Delays match OpenSTA within 15 % at nominal load |
| T2-2 | **Delay-optimal mapping:** in the forward pass, pick the match that minimizes arrival time; this gives the minimum depth for the cut set | Delay matches ABC `map` |
| T2-3 | **Required times and slack:** a backward pass from the outputs and register inputs, with the target taken from SDC or as the optimum plus a margin | Correct slack on every node |
| T2-4 | **Area recovery under delay constraints:** area flow, then exact area, but only accepting matches that do not violate required times | Delay equal to ABC, area within 2 % of ABC `map` |
| T2-5 | **Register boundaries:** treat register outputs as primary inputs and register inputs as primary outputs, with clock-to-Q and setup from the flop's Liberty data | Timing in the mapper is consistent with OpenSTA per register-to-register path |

**Milestone T2.** Delay-driven mapping on par with ABC on EPFL and R1–R5. The ABC
bridge stays as a fallback.

## T3: Load-dependent timing, sizing and buffering

| ID | Task | Acceptance |
|---|---|---|
| T3-1 | **NLDM evaluation:** interpolate the delay and slew tables by input slew and output load; estimate load as the sum of pin capacitances plus a wire estimate (fanout-based wire load) | Matches OpenSTA within 5 % on the mapped netlist (no wires) |
| T3-2 | **Incremental timer:** an internal STA on the netlist with incremental updates after local changes | Updates in O(affected cone) |
| T3-3 | **Gate sizing:** choose drive strengths (`_1`, `_2`, `_4` …) per instance to meet the required times at minimum area (greedy plus slack-driven iteration, Lagrangian relaxation later) | Better WNS than unsized mapping |
| T3-4 | **Fanout buffering:** buffer trees for high-fanout nets (a timing-driven Van Ginneken-style algorithm, or a simpler fanout splitting) | No net exceeds the library's max fanout, capacitance or transition |
| T3-5 | **Design rule fixing:** `max_transition`, `max_capacitance`, `max_fanout` from Liberty | Zero DRV violations in OpenSTA |
| T3-6 | **Correlation with P&R:** compare the mapper's timing with post-placement OpenROAD timing, and tune the wire-load model | Correlation reported per release |

## T4: Sequential and special cells

| ID | Task | Acceptance |
|---|---|---|
| T4-1 | **Flop mapping, generalizing M-2:** match `seq` registers against `ff` groups by edge, clear/preset (with polarity), enable (when the library has enable flops) and output phase (`Q`/`QN`); absorb a sync-reset mux or enable mux into the flop when that is cheaper | Every register idiom maps to the cheapest legal cell |
| T4-2 | **Clock-gating cells:** map `seq.clock_gate` to integrated clock-gating cells; never decompose it into logic | Clock-gate cells appear in the netlist |
| T4-3 | **Scan flops:** map to scan-capable flops when DFT is enabled (feeds P6) | Scan flops are selected; scan pins tie off in functional mode |
| T4-4 | **Synchronizers:** cells used in `seq.sync_*` are `dont_touch`, and special synchronizer flops are used if the library provides them | Synchronizers survive mapping intact |
| T4-5 | **Complex combinational cells:** XOR/XNOR, MUX2/MUX4, AOI/OAI, majority, full adder and half adder, matched through NPN like any other cell | These cells are used where cheaper; area improves on arithmetic |

## T5: Choices, multi-output cells and QoR

| ID | Task | Acceptance |
|---|---|---|
| T5-1 | **Structural choices:** consume `synth.choice` nodes (created by a choice-computation pass: balance, rewrite and refactor variants merged by SAT sweeping); enumerate cuts across choices | 5–10 % better area or delay on EPFL, as ABC reports with `dch` |
| T5-2 | **Multi-output matching:** full adders and half adders as multi-output cells (sum and carry from one cut pair) | Adder-heavy designs gain area |
| T5-3 | **Supergates:** compositions of 2–3 cells as matchable units | Delay gain on control logic |
| T5-4 | **Large cuts for wide functions:** k up to 8 for libraries with wide AOI and MUX4 cells | No loss of runtime above 2× |
| T5-5 | **Iterated mapping:** map, unmap to AIG, re-optimize, map again, with timing from the previous run | Converges in ≤ 3 iterations |

**Milestone T5.** QoR equal to or better than ABC `&nf` / `map` with `dch` on the
EPFL suite and the corpus, at no more than 2× ABC runtime.

## T6: Timing-driven integration

| ID | Task | Acceptance |
|---|---|---|
| T6-1 | **SDC-driven targets:** required times from user SDC (clocks, IO delays, false and multicycle paths) per path group | The mapper meets SDC on corpus designs before P&R |
| T6-2 | **Physical estimates:** use placement estimates (from an early global placement through OpenROAD, or a fast in-house placement) to estimate wire loads | Fewer P&R timing violations than with wire-load mapping |
| T6-3 | **Incremental and ECO mapping:** remap only changed cones; keep instance names elsewhere | An ECO touches only changed cones |
| T6-4 | **Multi-corner mapping:** optimize for the worst corner, check against all | Timing clean at every corner after mapping |

## T7: Production hardening

| ID | Task | Acceptance |
|---|---|---|
| T7-1 | Scale: 10 M-node AIGs, parallel cut enumeration per region, bounded memory | Within the P3 targets of the industrial plan |
| T7-2 | Determinism: identical output for identical input across runs and thread counts | Bit-identical netlists in CI |
| T7-3 | Library robustness: commercial foundry libraries (thousands of cells, CCS models, `pg_pin`s, unusual function syntax) | Every cell loads or is reported with a reason |
| T7-4 | Equivalence at scale: internal `cec` (expand cells, run SAT sweeping) for every mapping in CI; commercial LEC handoff files (P8-6 of the industrial plan) | Every corpus mapping proven |
| T7-5 | **ABC retirement decision:** turn the ABC bridge off by default once the in-house mapper is at least as good on 100 % of the corpus for area, delay and runtime; keep it as an option for cross-checking | Decision record in `docs/` |

---

## Verification strategy (all phases)

1. **Every mapping is proven equivalent.** Expand the netlist through the
   `cell_def` function regions into `synth`, then run combinational
   equivalence against the input AIG, with registers as cut points. A failed
   proof is a release blocker, not a warning.
2. **Matching unit tests.** For each library cell, a randomly generated cut
   with that function must match that cell, or a cheaper equivalent.
3. **Differential QoR.** CI fails if area or delay regresses by more than 1 %
   on any benchmark compared with the previous commit, unless it is waived.
4. **Fuzzing.** Random AIGs and random synthetic libraries (random functions,
   areas and delays) must always map or report "no cover", never crash,
   and must always be proven equivalent.

## Key data structures

| Structure | Notes |
|---|---|
| `Aig` (index-based) | `Vec<Node { fanin0: Lit, fanin1: Lit }>`, plus levels and fanout counts. A literal is a node index × 2 + complement bit. |
| `Cut` | Up to k leaves (sorted `u32`), a truth table (`u64` for k ≤ 6), a cost, an arrival time |
| `CutSet` | The best C cuts per node, in a fixed-size arena |
| `GateSet` | `HashMap<NpnClass, Vec<Match>>`; `Match { cell, perm, in_phase, out_phase }` |
| `Cover` | The best match per node in each phase, plus a reference count for area recovery |
| `Timer` | Arrival and required times per pin, NLDM evaluation, incremental update queue |

## Risks

| Risk | Mitigation |
|---|---|
| QoR stalls below ABC | Keep the ABC fallback; study ABC's source (`src/map/`, `src/aig/gia/giaNf.c`) as a reference; publish per-benchmark gaps |
| Liberty quirks in foundry libraries | A large library test suite; a tolerant parser with clear diagnostics |
| Runtime on large designs | Priority cuts, regional parallelism, profiling at every phase |
| Timing correlation with P&R | Physical estimates (T6-2); correlation tracking (T3-6) |
| A correctness bug reaches silicon | The mandatory equivalence proof on every mapping, plus a final LEC handoff |
