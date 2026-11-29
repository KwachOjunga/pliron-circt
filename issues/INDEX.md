# Issue index

Generated from the work plans. The order is the recommended solving order. Every issue depends only on lower-numbered issues.

| # | Title | Milestone | Depends on |
|---|---|---|---|
| [001](001-frontend-subset-spec.md) | Write the supported Verilog/SV frontend subset spec | M1 | – |
| [002](002-parser-decision.md) | Decide between `v-parser` and slang, then integrate the chosen parser | M1 | 001 |
| [003](003-elaboration.md) | Elaborate parameters and generate blocks, and flatten hierarchy (v1) | M1 | 002 |
| [004](004-four-state-policy.md) | Implement the 4-state → 2-state import policy | M1 | 001 |
| [005](005-process-lowering.md) | Lower `always` processes into `comb` and `seq` | M1 | 003, 004 |
| [006](006-memory-import.md) | Import memories as `seq.hlmem` with explicit conflict policies | M1 | 005 |
| [007](007-ir-sim-gate-g1.md) | Build an IR cycle simulator and the G1 co-simulation gate | M1 | 005, 006 |
| [008](008-synth-dialect.md) | Implement the `synth` dialect (`and_inv`, verifiers, form checks) | M1 | – |
| [009](009-lower-comb-bitwise.md) | Lower `comb` bitwise, mux and reduction ops to `synth` | M1 | 008 |
| [010](010-lower-comb-arith.md) | Lower `comb` arithmetic, shift and compare ops to `synth` | M1 | 009 |
| [011](011-memory-to-flops.md) | Lower `seq.hlmem` to flops that implement its policies | M1 | 006, 009 |
| [012](012-bitblast-strash.md) | Add bit-blasting, the strict-AIG pass, structural hashing and constant propagation | M1 | 010, 011 |
| [013](013-verification-tools.md) | Pin the lightweight verification tools: Yosys, ABC, eqy and the sky130 HD cell library | M1 | – |
| [014](014-aiger-io.md) | Write and read AIGER for `synth` | M1 | 012, 013 |
| [015](015-gate-g2.md) | G2: prove `synth` equivalent to the source RTL | M1 | 014, 007 |
| [016](016-netlist-dialect.md) | Implement the `netlist` dialect | M1 | 008 |
| [017](017-liberty-reader.md) | Read a Liberty subset into `netlist.cell_def` | M1 | 016, 013 |
| [018](018-abc-bridge.md) | Map combinational logic through ABC and import the result into `netlist` | M1 | 017, 014 |
| [019](019-register-mapping.md) | Map `seq` registers to library flops in-house | M1 | 017 |
| [020](020-ties-buffering.md) | Add tie cells, constant outputs and basic fanout buffering | M1 | 018, 019 |
| [021](021-netlist-emitter.md) | Emit gate-level Verilog from `netlist` | M1 | 020 |
| [022](022-gate-g3.md) | G3: prove the mapped netlist equivalent to `synth` and to the source | M1 | 021, 015 |
| [023](023-toolchain-pin.md) | Pin the physical-design toolchain and provide a container | M1 | – |
| [024](024-sdc-generation.md) | Generate SDC from `seq` clock information | M1 | 022, 023 |
| [025](025-orfs-integration.md) | Integrate with OpenROAD-flow-scripts using our netlist | M1 | 024, 023 |
| [026](026-floorplan-pdn.md) | Floorplan and power-grid defaults for the corpus | M1 | 025 |
| [027](027-timing-closure.md) | Close timing at every sky130 corner | M1 | 026 |
| [028](028-gate-g4.md) | G4: signoff with DRC, LVS, antenna and density checks | M1 | 027 |
| [029](029-gate-level-sim.md) | Gate-level simulation with SDF back-annotation | M1 | 028 |
| [030](030-m1-release.md) | Make the flow one command per design and reproducible (M1 definition of done) | M1 | 029 |
| [031](031-tm-liberty-timing.md) | Extend the Liberty model with timing tables and truth tables, and add an NPN library | M2 | 030 |
| [032](032-tm-oracle-harness.md) | Add mapping benchmarks and the ABC oracle harness | M2 | 031 |
| [033](033-tm-cuts.md) | Enumerate k-feasible priority cuts with truth tables | M2 | 032 |
| [034](034-tm-matching.md) | Boolean matching of cuts against the library | M2 | 033 |
| [035](035-tm-area-cover.md) | Area-oriented cover: area flow, exact area and phase assignment | M2 | 034 |
| [036](036-tm-delay.md) | Delay-oriented mapping with required times and area recovery | M2 | 035 |
| [037](037-tm-sizing-buffering.md) | NLDM timing, incremental STA, gate sizing and buffering | M2 | 036 |
| [038](038-tm-sequential.md) | Sequential and special cells: enable flops, ICGs, scan flops, synchronizers, complex gates | M2 | 037 |
| [039](039-tm-choices.md) | Structural choices, multi-output cells and supergates | M2 | 038 |
| [040](040-tm-timing-driven.md) | SDC-driven, placement-aware, incremental and multi-corner mapping | M2 | 039 |
| [041](041-tm-hardening.md) | Harden the mapper at scale, make it deterministic, and decide on retiring ABC | M2 | 040 |
| [042](042-ind-clock-reset-identity.md) | Clock-domain and reset-domain identity in the type system | M3 | 030 |
| [043](043-ind-state-memory-aggregates.md) | Complete the register, memory, aggregate, parameter, latch and tri-state contracts | M3 | 042 |
| [044](044-ind-interfaces.md) | Remove all string dispatch by moving to semantic interfaces | M3 | 030 |
| [045](045-ind-frontend-coverage.md) | Full synthesizable SV-2017 support, a VHDL frontend, diagnostics and the real-design corpus | M3 | 043 |
| [046](046-ind-hierarchy-scale.md) | Hierarchy-preserving, parallel and incremental compilation at the 5 M-gate scale | M3 | 044, 045 |
| [047](047-ind-qor.md) | Synthesis QoR: word-level optimization, datapath, FSM, AIG optimization, retiming | M3 | 046 |
| [048](048-ind-cdc-rdc-sdc.md) | CDC/RDC analysis and first-class SDC | M3 | 042 |
| [049](049-ind-dft.md) | DFT: scan insertion, rule checks, ATPG handoff, memory BIST, JTAG | M3 | 048 |
| [050](050-ind-low-power.md) | Low power: UPF, power-aware netlist, clock gating, power estimation | M3 | 046, 048 |
| [051](051-ind-handoff.md) | Industrial handoff: full Liberty, LEF/DEF and OpenDB, commercial P&R, memory compilers, ECO, LEC files | M3 | 046 |
| [052](052-ind-assurance.md) | Assurance: per-pass equivalence, SMT-proven rewrites, fuzzing, regression farm, tool qualification, test silicon | M3 | 030 |
| [053](053-ind-productization.md) | Productization: stable IR, CLI and API, documentation, LTS releases, PDK kits | M3 | 047, 051, 052 |
| [054](054-ind-debug-sv-printer.md) | Fix the behavioural SV printer or demote it to debug-only (audit C2–C5, C9–C11, H7, H10, H11, M13) | M3 | 030 |
