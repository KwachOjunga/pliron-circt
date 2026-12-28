# Unreleased

## Added

  - `netlist::map_enables` gives registers that keep their value flops with an enable, where
    that is smaller than a multiplexer in front of a flop.
  - `netlist::map_registers_with` can choose scan flops, with their scan pins tied off.
  - `netlist::map_clock_gates` maps `seq.clock_gate` to a clock gate cell, and never to logic.
    `netlist::expand_cells` turns it back.
  - The forms of `synth` allow `seq.clock_gate`. `synth::module_to_aig` refuses it, as AIGER
    has no gated clocks.

## Changed

  - `netlist::Timer` does not time the nets of clocks, so that `netlist::size_cells` puts no
    buffer behind a clock gate.

# v0.4.0

A breaking release, for one attribute of `seq.hlmem`. It adds the way from the
dialects to gates and to a layout: the `synth` dialect (and-inverter graphs), the
`netlist` dialect (cell libraries, technology mapping, timing and sizing), and a flow
that takes the reference designs from Verilog to GDSII. Both dialects are on by
default.

## Breaking

  - `seq.hlmem` requires a second attribute, `write_conflict` (`last-wins` or
    `undefined`), which says what two writes to one word on one edge store.
    `HLMemOp::new` sets `undefined`, which is what the op meant before. IR text
    without the attribute no longer verifies.

## Added

  - The text of the Apache License 2.0, which the crate already declared, as `LICENSE`.
  - Releases on GitHub have `v-parser`, the SystemVerilog importer, as a binary for
    Linux and Windows.
  - `netlist::Timer` is a static timing analysis of a mapped module, with the slews and loads that
    each cell has. `netlist::size_cells` chooses drive strengths with it, and adds buffers where a
    limit of the library needs them.
  - `netlist::map_for_delay` maps logic to cells for the least delay, or for a target, and saves
    area where there is time left. `GateDelays` has the delays of a library for one slew and load.
  - `netlist::map_for_area` maps logic to cells for the least area, without ABC. It needs less
    area than `amap` for the same graph, but more than ABC with `dch`, so the flow still uses
    ABC. `CutLimits` has the new field `redundant`.
  - `GateSet::match_cut` finds the cells that can take the place of the logic in a cut, and
    how to connect them.
  - `synth::CutSets`: the best cuts of each node of a graph, of up to 6 leaves, with their
    truth tables. The caller decides which are the best.
  - Mapping benchmarks: area, delay and runtime of ABC on the EPFL and ISCAS'85 circuits and
    the logic of R1–R5, as a table in each CI run. `make benchmarks` downloads the circuits.
  - `synth::AigView`: the levels and readers of each node of an `Aig`. `netlist::Cones`, the
    combinational logic of a module as an `Aig`, is public, with the value of each node.
  - `netlist::GateSet` finds the cells of a library that can compute a function, with
    `synth::TruthTable` and exact NPN classes (`synth::NpnClass`).
  - `netlist::read_timing` reads pin capacitances and NLDM delay tables from a Liberty file.
  - `make -C designs/R1 gds` takes a reference design from Verilog to `out/R1`: the GDSII,
    netlists, constraints, reports and proofs, after every gate. Two runs give the same
    files. See `docs/gdsii_flow.md`, also for the known limitations.
  - Gate-level simulation: the layouts of R1–R4, with the delays of their cells and wires,
    repeat a trace of the source at the slow and the fast corner. `make tools` now also
    installs Icarus Verilog, and downloads the suite again if it is missing.
  - Gate G4: the GDSII files of R1–R5 pass DRC in KLayout and Magic, LVS in Netgen, and the
    checks of antennas and maximum density.
  - R1–R5 go from Verilog to a GDSII file, with OpenROAD for place and route. The netlist
    after routing is proved equal to the source, and the timing is met at the slow, the
    typical and the fast corner.
  - `netlist::write_sdc` writes timing constraints: a clock for each clock port, I/O
    delays, and a false path for each asynchronous reset.
  - `DesignConfig` reads `clock_period_ns`.
  - A container image with the pinned physical-design tools, and `make flow-doctor`,
    which checks them.
  - Gate G3: the written netlists of R1–R5 are proved equal to their source.
  - `netlist::expand_cells` turns cells back into `synth` logic and registers.
  - `netlist::write_verilog` writes a fully mapped design as a structural Verilog
    netlist, with every name escaped or refused.
  - `netlist::map_ties` gives constants tie cells, and `netlist::buffer_fanout` limits
    the readers of a net with trees of buffers. With them R1–R5 are fully mapped.
  - `NetlistForm::Mapped` allows words at ports, as wiring. They were an error.
  - `netlist::map_registers` replaces registers by the flops of a library, chosen
    by reset value and polarity, with an inverter on the reset where no flop has the
    right polarity.
  - `synth::lower_sync_resets` turns synchronous resets into logic in front of a
    `seq.compreg`.
  - `seq.from_reset` and `seq.to_reset` give a net the type `i1` or `!seq.reset`.
  - `netlist::map_with_abc` replaces the combinational logic of a strict AIG by
    cells that ABC chooses. Registers stay as they are.
    `LibraryOp::mark_dont_use` excludes a cell, and
    `flow/sky130_fd_sc_hd.dont_use` lists the ones to exclude for sky130.
  - `NetlistForm::Partial` allows words at ports, registers and instances, as the
    bit-blasted form of `synth` does.
  - `netlist::read_liberty` reads the cells of a Liberty file into a
    `netlist.library`: pins, functions, flops, `area` and `dont_use`. Cells that
    a definition cannot describe, such as tri-state buffers, become black boxes
    and are reported.
  - The `netlist` dialect (feature `netlist`, on by default): cell libraries
    (`netlist.library`, `netlist.cell_def`), instances of their cells
    (`netlist.cell`, `netlist.tie`), and the checks `check_netlist` and
    `is_fully_mapped` of a whole module. See `docs/netlist_dialect.md`.
  - Gate G2: ABC proves the strict AIGs of R1–R5 equal to their source, as read
    by Yosys. `synth::lower_memories` now names the registers of a memory after
    it, and the importer names memories.
  - `synth::Aig` reads and writes binary AIGER, the format of ABC and of
    equivalence checkers. `synth::module_to_aig` exports a strict AIG, with
    resets folded into the next state, and `synth::aig_to_module` imports one.
  - `synth::lower_to_strict_aig` takes a block from synth form to a strict AIG:
    single-bit nodes with at most two operands, without duplicates or constant
    operands. Its parts `bit_blast` and `split_and_inv` are public too.
  - `synth::lower_memories` builds `seq.hlmem` out of registers, and implements
    both of its policies. `synth::lower_memory_to_macro` replaces a memory by
    an instance of an external module, as a stub for SRAM macros.
  - The `synth` dialect (feature `synth`, on by default): `synth.and_inv`,
    the node of an and-inverter graph, with `canonicalize_and_inv` and the
    form checks `check_form`, `is_synth_form`, `is_bit_blasted` and
    `is_strict_aig`. See `docs/synth_dialect.md`.
  - `synth::lower_comb` lowers every `comb` op but routing to `synth.and_inv`.
    `LowerOptions` chooses ripple-carry or Kogge-Stone adders, and array or
    Wallace multipliers. Division and remainder by zero become all ones.
  - `synth::lower_comb_bitwise` lowers only `comb` `and`, `or`, `xor`, `not`, `mux`,
    `any`, `all` and `parity` to `synth.and_inv`, and `synth::remove_wires`
    removes `hw.wire`. Gate G1 also checks the lowered designs.
  - `comb::CombFn`: the function a `comb` op computes, decoded once and
    applied to values without a `Context`. The constant folder uses it too.
    `comb::EvalError` is now public and implements `Error`.
  - `tools/irsim`: a cycle simulator for `hw` / `comb` / `seq` IR, and gate
    G1, which compares the imported IR of R1–R5 with Verilator on the
    original RTL. It is a workspace tool and is not published.

# v0.3.0

A breaking release. It makes the dialects' verifiers total and stricter (the
soundness audit in `docs/soundness_audit.md`), gives modules a real port
signature, and changes several public signatures. This entry lists every
change since 0.2.0, including those already published in 0.2.1, which has no
entry of its own.

## Breaking: API

  - `hw::ModuleOp::new` and `hw::ExternModuleOp::new` take a
    `TypedHandle<ModuleType>` signature instead of a list of input types.
    Build it with `ModuleType::from_ports(ctx, &[(name, ty)], &[(name, ty)])`
    (audit M3).
  - Attribute accessors on `comb`, `hw`, `seq` and `sv` ops return
    `pliron::result::Result` instead of panicking on a missing attribute:
    `predicate`, `low_bit`, `count`, `instance_name`, `module_name`, `name`,
    `target`, `operator`, `value`, `width`, `is_async_reset`,
    `reset_polarity`, `read_during_write` (audit H1).
  - `comb::eval`: `eval_not`, `eval_neg` and `eval_all` return
    `Result<APInt, EvalError>`. `eval_extract` takes the result width
    (`res_width`).
  - `hw::cycles::check_comb_cycles` takes the module body (`Ptr<BasicBlock>`)
    instead of a `ModuleOp`. `is_combinational_op` and
    `assert_binary_arithmetic` are removed.
  - `comb` constructors no longer assert operand widths. The verifier is the
    single authority (audit M16).

## Breaking: IR that no longer verifies

  - Clocks, resets and memory handles cannot be used as data. Ops that
    compute, reinterpret or store bits accept data types only (audit H5, H8,
    H12; `docs/type_classes.md`).
  - `hw.output` must match the module's declared outputs, and `hw.instance`
    must match its callee's ports. `hw::validation::validate_design` rejects
    duplicate symbols, unresolved callees and recursive instantiation (M3).
  - Combinational cycles in an `hw.module` are rejected, through any op that
    does not declare a state boundary (H4, H6).
  - `seq.firreg` with an asynchronous reset needs a constant reset value.
    Memory ports must take their memory directly from a `seq.hlmem`, and
    addresses must be at least `ceil(log2(depth))` bits. No module port may
    carry a `!seq.mem` (M5, H12).

## Added

  - `type_class`: `TypeClassInterface` classifies every type as data, clock,
    reset, storage or reference.
  - `state_boundary`: `StateBoundaryInterface`, for ops that break a
    combinational path (registers, registered memory reads).
  - `hw::Ports`, `hw::module_ports`, `ModuleOp::ports`,
    `ModuleOp::declare_outputs`, `ModuleType::from_ports`, `input_types`,
    `output_types`, and `hw::validation::validate_design`.
  - A `fuzzing` feature that exposes `comb` evaluation to the fuzz targets in
    `fuzz/`. It is not a stable API.

## Fixed

  - Verifiers no longer panic on missing or malformed attributes. Width
    arithmetic is checked, and integer attributes that do not fit in 64 bits
    are rejected instead of truncated (H1, H2, H9).
  - `validate_module` verifies nested ops before reading them (H3).
  - Folding `concat`, `extract`, `replicate` and shifts by 2^64 or more gives
    the right result (C7, C8).
  - Op dispatch compares dialect and name (C1). The canonicalizer no longer
    panics on swaps and non-binary ops (M12).
  - SV lowering checks memory sources before changing the module (H11).

## Build

  - Each dialect feature declares its real dependencies, and builds and tests
    on its own (`ci/check-features.sh`; M11).
  - Lints that catch silent errors (`unwrap`, `expect`, unchecked indexing and
    arithmetic) are on for the crate, and `pre-ci.sh` runs in CI.

# v0.2.0

  - Remove [`parser`](sv::parser) from `sv` dialect module.
  - Breaking change; expose dialect operations and types at the base module.
