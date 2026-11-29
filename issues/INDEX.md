# Issue index

Generated from the work plans. The order is the recommended solving order. Every issue depends only on lower-numbered issues.

| # | Title | Milestone | Depends on |
|---|---|---|---|
| [001](001-cycle-verifier.md) | Make combinational-cycle detection an iterative, interface-based module verifier (audit H4, H6) | M1 | – |
| [002](002-seq-contract.md) | Tighten the `seq` state contract: async reset values and memory addressing (audit M5) | M1 | – |
| [003](003-frontend-subset-spec.md) | Write the supported Verilog/SV frontend subset spec | M1 | – |
| [004](004-parser-decision.md) | Decide between `v-parser` and slang, then integrate the chosen parser | M1 | 003 |
| [005](005-elaboration.md) | Elaborate parameters and generate blocks, and flatten hierarchy (v1) | M1 | 004 |
| [006](006-four-state-policy.md) | Implement the 4-state → 2-state import policy | M1 | 003 |
| [007](007-process-lowering.md) | Lower `always` processes into `comb` and `seq` | M1 | 005, 006, 002, 001 |
| [008](008-memory-import.md) | Import memories as `seq.hlmem` with explicit conflict policies | M1 | 007 |
| [009](009-ir-sim-gate-g1.md) | Build an IR cycle simulator and the G1 co-simulation gate | M1 | 007, 008 |
| [010](010-synth-dialect.md) | Implement the `synth` dialect (`and_inv`, verifiers, form checks) | M1 | 001 |
| [011](011-lower-comb-bitwise.md) | Lower `comb` bitwise, mux and reduction ops to `synth` | M1 | 010 |
| [012](012-lower-comb-arith.md) | Lower `comb` arithmetic, shift and compare ops to `synth` | M1 | 011 |
| [013](013-memory-to-flops.md) | Lower `seq.hlmem` to flops that implement its policies | M1 | 008, 011 |
| [014](014-bitblast-strash.md) | Add bit-blasting, the strict-AIG pass, structural hashing and constant propagation | M1 | 012, 013 |
| [015](015-verification-tools.md) | Pin the lightweight verification tools: Yosys, ABC, eqy and the sky130 HD cell library | M1 | – |
| [016](016-aiger-io.md) | Write and read AIGER for `synth` | M1 | 014, 015 |
| [017](017-gate-g2.md) | G2: prove `synth` equivalent to the source RTL | M1 | 016, 009 |
| [018](018-netlist-dialect.md) | Implement the `netlist` dialect | M1 | 010 |
| [019](019-liberty-reader.md) | Read a Liberty subset into `netlist.cell_def` | M1 | 018, 015 |
| [020](020-abc-bridge.md) | Map combinational logic through ABC and import the result into `netlist` | M1 | 019, 016 |
| [021](021-register-mapping.md) | Map `seq` registers to library flops in-house | M1 | 019, 002 |
| [022](022-ties-buffering.md) | Add tie cells, constant outputs and basic fanout buffering | M1 | 020, 021 |
| [023](023-netlist-emitter.md) | Emit gate-level Verilog from `netlist` | M1 | 022 |
| [024](024-gate-g3.md) | G3: prove the mapped netlist equivalent to `synth` and to the source | M1 | 023, 017 |
| [025](025-toolchain-pin.md) | Pin the physical-design toolchain and provide a container | M1 | – |
| [026](026-sdc-generation.md) | Generate SDC from `seq` clock information | M1 | 024, 025 |
| [027](027-orfs-integration.md) | Integrate with OpenROAD-flow-scripts using our netlist | M1 | 026, 025 |
| [028](028-floorplan-pdn.md) | Floorplan and power-grid defaults for the corpus | M1 | 027 |
| [029](029-timing-closure.md) | Close timing at every sky130 corner | M1 | 028 |
| [030](030-gate-g4.md) | G4: signoff with DRC, LVS, antenna and density checks | M1 | 029 |
| [031](031-gate-level-sim.md) | Gate-level simulation with SDF back-annotation | M1 | 030 |
| [032](032-m1-release.md) | Make the flow one command per design and reproducible (M1 definition of done) | M1 | 031 |
| [033](033-tm-liberty-timing.md) | Extend the Liberty model with timing tables and truth tables, and add an NPN library | M2 | 032 |
| [034](034-tm-oracle-harness.md) | Add mapping benchmarks and the ABC oracle harness | M2 | 033 |
| [035](035-tm-cuts.md) | Enumerate k-feasible priority cuts with truth tables | M2 | 034 |
| [036](036-tm-matching.md) | Boolean matching of cuts against the library | M2 | 035 |
| [037](037-tm-area-cover.md) | Area-oriented cover: area flow, exact area and phase assignment | M2 | 036 |
| [038](038-tm-delay.md) | Delay-oriented mapping with required times and area recovery | M2 | 037 |
| [039](039-tm-sizing-buffering.md) | NLDM timing, incremental STA, gate sizing and buffering | M2 | 038 |
| [040](040-tm-sequential.md) | Sequential and special cells: enable flops, ICGs, scan flops, synchronizers, complex gates | M2 | 039 |
| [041](041-tm-choices.md) | Structural choices, multi-output cells and supergates | M2 | 040 |
| [042](042-tm-timing-driven.md) | SDC-driven, placement-aware, incremental and multi-corner mapping | M2 | 041 |
| [043](043-tm-hardening.md) | Harden the mapper at scale, make it deterministic, and decide on retiring ABC | M2 | 042 |
| [044](044-ind-clock-reset-identity.md) | Clock-domain and reset-domain identity in the type system | M3 | 032 |
| [045](045-ind-state-memory-aggregates.md) | Complete the register, memory, aggregate, parameter, latch and tri-state contracts | M3 | 044 |
| [046](046-ind-interfaces.md) | Remove all string dispatch by moving to semantic interfaces | M3 | 032 |
| [047](047-ind-frontend-coverage.md) | Full synthesizable SV-2017 support, a VHDL frontend, diagnostics and the real-design corpus | M3 | 045 |
| [048](048-ind-hierarchy-scale.md) | Hierarchy-preserving, parallel and incremental compilation at the 5 M-gate scale | M3 | 046, 047 |
| [049](049-ind-qor.md) | Synthesis QoR: word-level optimization, datapath, FSM, AIG optimization, retiming | M3 | 048 |
| [050](050-ind-cdc-rdc-sdc.md) | CDC/RDC analysis and first-class SDC | M3 | 044 |
| [051](051-ind-dft.md) | DFT: scan insertion, rule checks, ATPG handoff, memory BIST, JTAG | M3 | 050 |
| [052](052-ind-low-power.md) | Low power: UPF, power-aware netlist, clock gating, power estimation | M3 | 048, 050 |
| [053](053-ind-handoff.md) | Industrial handoff: full Liberty, LEF/DEF and OpenDB, commercial P&R, memory compilers, ECO, LEC files | M3 | 048 |
| [054](054-ind-assurance.md) | Assurance: per-pass equivalence, SMT-proven rewrites, fuzzing, regression farm, tool qualification, test silicon | M3 | 032 |
| [055](055-ind-productization.md) | Productization: stable IR, CLI and API, documentation, LTS releases, PDK kits | M3 | 049, 053, 054 |
| [056](056-ind-debug-sv-printer.md) | Fix the behavioural SV printer or demote it to debug-only (audit C2–C5, C9–C11, H7, H10, H11, M13) | M3 | 032 |
