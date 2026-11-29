# Issue index

Generated from the work plans. The order is the recommended solving order. Every issue depends only on lower-numbered issues.

| # | Title | Milestone | Depends on |
|---|---|---|---|
| [001](001-reference-corpus.md) | Add reference designs R1–R5 with testbenches | M1 | – |
| [002](002-type-classification.md) | Add a type-classification interface and stop clock, reset and memory laundering (audit H5, H8, H12) | M1 | – |
| [003](003-module-signatures.md) | Give `hw.module` an output signature and check instances against it (audit M3) | M1 | – |
| [004](004-cycle-verifier.md) | Make combinational-cycle detection an iterative, interface-based module verifier (audit H4, H6) | M1 | 002 |
| [005](005-seq-contract.md) | Tighten the `seq` state contract: async reset values and memory addressing (audit M5) | M1 | 002 |
| [006](006-frontend-subset-spec.md) | Write the supported Verilog/SV frontend subset spec | M1 | 001 |
| [007](007-parser-decision.md) | Decide between `v-parser` and slang, then integrate the chosen parser | M1 | 006 |
| [008](008-elaboration.md) | Elaborate parameters and generate blocks, and flatten hierarchy (v1) | M1 | 007, 003 |
| [009](009-four-state-policy.md) | Implement the 4-state → 2-state import policy | M1 | 006 |
| [010](010-process-lowering.md) | Lower `always` processes into `comb` and `seq` | M1 | 008, 009, 005, 004 |
| [011](011-memory-import.md) | Import memories as `seq.hlmem` with explicit conflict policies | M1 | 010 |
| [012](012-ir-sim-gate-g1.md) | Build an IR cycle simulator and the G1 co-simulation gate | M1 | 010, 011 |
| [013](013-synth-dialect.md) | Implement the `synth` dialect (`and_inv`, verifiers, form checks) | M1 | 002, 004 |
| [014](014-lower-comb-bitwise.md) | Lower `comb` bitwise, mux and reduction ops to `synth` | M1 | 013 |
| [015](015-lower-comb-arith.md) | Lower `comb` arithmetic, shift and compare ops to `synth` | M1 | 014 |
| [016](016-memory-to-flops.md) | Lower `seq.hlmem` to flops that implement its policies | M1 | 011, 014 |
| [017](017-bitblast-strash.md) | Add bit-blasting, the strict-AIG pass, structural hashing and constant propagation | M1 | 015, 016 |
| [018](018-verification-tools.md) | Pin the lightweight verification tools: Yosys, ABC, eqy and the sky130 HD cell library | M1 | – |
| [019](019-aiger-io.md) | Write and read AIGER for `synth` | M1 | 017, 018 |
| [020](020-gate-g2.md) | G2: prove `synth` equivalent to the source RTL | M1 | 019, 012 |
| [021](021-netlist-dialect.md) | Implement the `netlist` dialect | M1 | 013 |
| [022](022-liberty-reader.md) | Read a Liberty subset into `netlist.cell_def` | M1 | 021, 018 |
| [023](023-abc-bridge.md) | Map combinational logic through ABC and import the result into `netlist` | M1 | 022, 019 |
| [024](024-register-mapping.md) | Map `seq` registers to library flops in-house | M1 | 022, 005 |
| [025](025-ties-buffering.md) | Add tie cells, constant outputs and basic fanout buffering | M1 | 023, 024 |
| [026](026-netlist-emitter.md) | Emit gate-level Verilog from `netlist` | M1 | 025 |
| [027](027-gate-g3.md) | G3: prove the mapped netlist equivalent to `synth` and to the source | M1 | 026, 020 |
| [028](028-toolchain-pin.md) | Pin the physical-design toolchain and provide a container | M1 | – |
| [029](029-sdc-generation.md) | Generate SDC from `seq` clock information | M1 | 027, 028 |
| [030](030-orfs-integration.md) | Integrate with OpenROAD-flow-scripts using our netlist | M1 | 029, 028 |
| [031](031-floorplan-pdn.md) | Floorplan and power-grid defaults for the corpus | M1 | 030 |
| [032](032-timing-closure.md) | Close timing at every sky130 corner | M1 | 031 |
| [033](033-gate-g4.md) | G4: signoff with DRC, LVS, antenna and density checks | M1 | 032 |
| [034](034-gate-level-sim.md) | Gate-level simulation with SDF back-annotation | M1 | 033 |
| [035](035-m1-release.md) | Make the flow one command per design and reproducible (M1 definition of done) | M1 | 034 |
| [036](036-tm-liberty-timing.md) | Extend the Liberty model with timing tables and truth tables, and add an NPN library | M2 | 035 |
| [037](037-tm-oracle-harness.md) | Add mapping benchmarks and the ABC oracle harness | M2 | 036 |
| [038](038-tm-cuts.md) | Enumerate k-feasible priority cuts with truth tables | M2 | 037 |
| [039](039-tm-matching.md) | Boolean matching of cuts against the library | M2 | 038 |
| [040](040-tm-area-cover.md) | Area-oriented cover: area flow, exact area and phase assignment | M2 | 039 |
| [041](041-tm-delay.md) | Delay-oriented mapping with required times and area recovery | M2 | 040 |
| [042](042-tm-sizing-buffering.md) | NLDM timing, incremental STA, gate sizing and buffering | M2 | 041 |
| [043](043-tm-sequential.md) | Sequential and special cells: enable flops, ICGs, scan flops, synchronizers, complex gates | M2 | 042 |
| [044](044-tm-choices.md) | Structural choices, multi-output cells and supergates | M2 | 043 |
| [045](045-tm-timing-driven.md) | SDC-driven, placement-aware, incremental and multi-corner mapping | M2 | 044 |
| [046](046-tm-hardening.md) | Harden the mapper at scale, make it deterministic, and decide on retiring ABC | M2 | 045 |
| [047](047-ind-clock-reset-identity.md) | Clock-domain and reset-domain identity in the type system | M3 | 035 |
| [048](048-ind-state-memory-aggregates.md) | Complete the register, memory, aggregate, parameter, latch and tri-state contracts | M3 | 047 |
| [049](049-ind-interfaces.md) | Remove all string dispatch by moving to semantic interfaces | M3 | 035 |
| [050](050-ind-frontend-coverage.md) | Full synthesizable SV-2017 support, a VHDL frontend, diagnostics and the real-design corpus | M3 | 048 |
| [051](051-ind-hierarchy-scale.md) | Hierarchy-preserving, parallel and incremental compilation at the 5 M-gate scale | M3 | 049, 050 |
| [052](052-ind-qor.md) | Synthesis QoR: word-level optimization, datapath, FSM, AIG optimization, retiming | M3 | 051 |
| [053](053-ind-cdc-rdc-sdc.md) | CDC/RDC analysis and first-class SDC | M3 | 047 |
| [054](054-ind-dft.md) | DFT: scan insertion, rule checks, ATPG handoff, memory BIST, JTAG | M3 | 053 |
| [055](055-ind-low-power.md) | Low power: UPF, power-aware netlist, clock gating, power estimation | M3 | 051, 053 |
| [056](056-ind-handoff.md) | Industrial handoff: full Liberty, LEF/DEF and OpenDB, commercial P&R, memory compilers, ECO, LEC files | M3 | 051 |
| [057](057-ind-assurance.md) | Assurance: per-pass equivalence, SMT-proven rewrites, fuzzing, regression farm, tool qualification, test silicon | M3 | 035 |
| [058](058-ind-productization.md) | Productization: stable IR, CLI and API, documentation, LTS releases, PDK kits | M3 | 052, 056, 057 |
| [059](059-ind-debug-sv-printer.md) | Fix the behavioural SV printer or demote it to debug-only (audit C2–C5, C9–C11, H7, H10, H11, M13) | M3 | 035 |
