//! Gate G2: the strict AIG of each reference design R1–R5 is equivalent to
//! its source, for every input and every state.
//!
//! G1 compares simulations. This is a proof, by ABC, and the reader of the
//! source is Yosys, which shares no code with `v-parser`.
//!
//! **What is proved.** Our registers need not be those of the source: R3
//! keeps its read data in three registers where the source has one. So the
//! registers are not paired. Instead, a function `h` gives the state of the
//! source for each state of ours. For every state `s` of ours and input `i`:
//!
//! ```text
//! out_source(h(s), i)  = out_ours(s, i)
//! next_source(h(s), i) = h(next_ours(s, i))
//! ```
//!
//! By induction, a run of ours from `s` has the outputs of a run of the source
//! from `h(s)`, forever. This is one combinational check.
//!
//! `h` is found by name: the importer makes an `hw.wire` for each variable of
//! the source, whose value is a function of our registers. A wrong `h` can make
//! the proof fail, but cannot make it succeed for designs that differ.
//!
//! **What is assumed or checked in another way:**
//! - Where the source gives `x`, Yosys takes 0. The design that is proved equal
//!   is then one of those that the source allows.
//! - AIGER has no asynchronous resets. Both sides treat them as synchronous,
//!   and the sets of registers that have one are compared.
//! - AIGER has no clocks. Yosys must find only rising edges, and the export
//!   allows only one clock.
//!
//! With `REQUIRE_TOOLS=1` the gate fails when the tools are missing. By default
//! it is skipped, with a message.

mod common;

use common::tools::Tools;
use common::{FAST, SMALL, Sources, config, lower, mutate, mutation, sources};
use pliron::{
    basic_block::BasicBlock,
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::{Op, verify_op},
    operation::Operation,
    r#type::Typed,
    value::Value,
};
use pliron_circt::{
    hw::{ModuleOp, OutputOp, WireOp, compute_type_bitwidth},
    seq::{FirRegOp, HLMemOp, MemoryType},
    synth::{
        Aig, AigLit, AigOutput, InitialState, LowerOptions, lower_memories, module_to_aig,
        remove_wires,
    },
};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use v_parser::driver::compile_sources;

/// The names that Yosys gives a bit, which may have several.
fn names(name: &Option<String>) -> impl Iterator<Item = &str> {
    name.iter().flat_map(|n| n.split(' '))
}

/// The names of the bits of `word`.
fn bit_names(word: &str, width: u64) -> Vec<String> {
    match width {
        1 => vec![word.to_string()],
        _ => (0..width).map(|k| format!("{word}[{k}]")).collect(),
    }
}

/// The source as Yosys reads it, and the registers with an asynchronous reset.
fn read_source(tools: &Tools, design: &str) -> (Aig, BTreeSet<String>) {
    let cfg = config(design);
    let top = cfg.top.expect("top in config.toml");
    let files: Vec<String> = sources(design).into_iter().map(|(path, _)| path).collect();
    let map = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/adff_to_sdff.v");
    for file in ["source.aig", "async.txt"] {
        let _ = std::fs::remove_file(tools.dir.join(file));
    }
    let script = [
        format!("read_verilog -sv {}", files.join(" ")),
        format!("hierarchy -check -top {top}"),
        "proc; flatten; opt_clean".into(),
        // No memory_dff, which would move registers into the memories.
        "memory_collect; memory_map; opt_clean".into(),
        "select -assert-none r:CLK_POLARITY=0".into(),
        "tee -q -o async.txt select -list t:$adff %co1 w:* %i".into(),
        format!("techmap -map {}", map.display()),
        // Clocks become implicit, and logic becomes ANDs.
        "dffunmap; formalff -clk2ff; delete -port w:clk".into(),
        "setundef -zero; techmap; setundef -zero; aigmap; opt_clean".into(),
        "write_aiger -symbols source.aig".into(),
    ];
    tools.run(&tools.yosys, &["-q", "-p"], &script.join("; "));
    let read = |file: &str| std::fs::read(tools.dir.join(file)).expect("Yosys writes the file");
    let aig = Aig::read(&read("source.aig")).expect("a file that Yosys wrote");
    let text = String::from_utf8(read("async.txt")).expect("UTF-8");
    let prefix = format!("{top}/");
    let is_async = text.lines().map(|l| {
        let name = l.strip_prefix(&prefix).expect("a wire of the top module");
        name.to_string()
    });
    (aig, is_async.collect())
}

/// Our side of the comparison.
struct Ours {
    aig: Aig,
    /// Which output of `aig` holds each bit of a variable of the source. These
    /// outputs come after those of the design.
    probes: HashMap<String, usize>,
    is_async: BTreeSet<String>,
}

/// Import and lower the design, with an extra output for each variable that
/// has a bit in `wanted`.
fn build(design: &str, srcs: &Sources, options: LowerOptions, wanted: &BTreeSet<&str>) -> Ours {
    let refs: Vec<(&str, &str)> = srcs.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let mut ctx = Context::new();
    let res = compile_sources(&mut ctx, &refs, &config(design));
    assert!(!res.has_errors, "{design}: {}", res.render_diagnostics());
    let [module] = res.modules.as_slice() else {
        panic!("{design}: expected one flat module");
    };
    let body = module.get_body(&ctx);

    let mut is_async = BTreeSet::new();
    let mut variables: Vec<(String, Value)> = Vec::new();
    let mut memories: Vec<(String, u64)> = Vec::new();
    for op in body.deref(&ctx).iter(&ctx) {
        if let Some(wire) = Operation::get_op::<WireOp>(op, &ctx) {
            let name = String::from(wire.name(&ctx).expect("a name"));
            let source = wire.input(&ctx).defining_op();
            let reg = source.and_then(|op| Operation::get_op::<FirRegOp>(op, &ctx));
            if reg.is_some_and(|r| r.is_async_reset(&ctx).expect("the kind of reset")) {
                is_async.insert(name.clone());
            }
            variables.push((name, wire.result(&ctx)));
        } else if let Some(memory) = Operation::get_op::<HLMemOp>(op, &ctx) {
            let handle = memory.result(&ctx);
            let ty = handle.get_type(&ctx);
            let depth = ty
                .deref(&ctx)
                .downcast_ref::<MemoryType>()
                .map(|t| t.depth());
            if let (Some(name), Some(depth)) = (handle.given_name(&ctx), depth) {
                memories.push((name.to_string(), depth));
            }
        }
    }
    let mut bits: Vec<String> = Vec::new();
    probe(&mut ctx, module, body, variables, wanted, &mut bits);
    // The words of the memories exist only now.
    remove_wires(&mut ctx, body).expect("remove wires");
    lower_memories(&mut ctx, body).expect("lower memories");
    let registers: HashMap<String, Value> = body
        .deref(&ctx)
        .iter(&ctx)
        .flat_map(|op| op.deref(&ctx).results().collect::<Vec<_>>())
        .filter_map(|v| Some((v.given_name(&ctx)?.to_string(), v)))
        .collect();
    let registers = &registers;
    let words = memories.iter().flat_map(|(name, depth)| {
        (0..*depth).filter_map(move |i| {
            let word = registers.get(&format!("{name}_{i}"))?;
            Some((format!("{name}[{i}]"), *word))
        })
    });
    let words: Vec<(String, Value)> = words.collect();
    probe(&mut ctx, module, body, words, wanted, &mut bits);
    verify_op(module, &ctx).expect("the module with probes verifies");

    lower(&mut ctx, &res.modules, options);
    let aig = module_to_aig(&ctx, module, InitialState::Unknown).expect("export");
    let first = aig.outputs.len() - bits.len();
    let probes = bits.into_iter().enumerate();
    Ours {
        aig,
        probes: probes.map(|(i, name)| (name, first + i)).collect(),
        is_async,
    }
}

/// Add an output for each of `variables` with a bit in `wanted`, and the
/// names of its bits to `bits`.
fn probe(
    ctx: &mut Context,
    module: &ModuleOp,
    body: Ptr<BasicBlock>,
    variables: Vec<(String, Value)>,
    wanted: &BTreeSet<&str>,
    bits: &mut Vec<String>,
) {
    let output = body.deref(ctx).get_terminator(ctx).expect("hw.output");
    let mut values: Vec<Value> = output.deref(ctx).operands().collect();
    let ports = module.ports(ctx).expect("ports").outputs;
    let mut names: Vec<String> = ports.iter().map(|p| p.name.to_string()).collect();
    for (name, v) in variables {
        let width = compute_type_bitwidth(ctx, v.get_type(ctx)).expect("a width");
        let own = bit_names(&name, width);
        if own.iter().any(|n| wanted.contains(n.as_str())) {
            names.push(format!("probe_{}", names.len()));
            values.push(v);
            bits.extend(own);
        }
    }
    let new = OutputOp::new(ctx, values);
    new.get_operation().insert_before(ctx, output);
    Operation::erase(output, ctx);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    module.declare_outputs(ctx, &names).expect("valid names");
}

/// Add the ANDs of `from` to `to`, for these values of its inputs and latches.
/// Returns the value of each variable.
fn copy(to: &mut Aig, from: &Aig, inputs: &[AigLit], latches: &[AigLit]) -> Vec<AigLit> {
    assert_eq!(inputs.len(), from.inputs.len());
    assert_eq!(latches.len(), from.latches.len());
    let mut vars = vec![AigLit::FALSE];
    vars.extend(inputs);
    vars.extend(latches);
    for [a, b] in &from.ands {
        let (a, b) = (value(&vars, *a), value(&vars, *b));
        let var = to.and_var(to.ands.len()).expect("few variables");
        to.ands.push([a.max(b), a.min(b)]);
        vars.push(AigLit::new(var).expect("few variables"));
    }
    vars
}

fn value(vars: &[AigLit], lit: AigLit) -> AigLit {
    vars[lit.var() as usize].invert_if(lit.is_inverted())
}

/// Whether `lit` depends on an input.
fn reads_input(aig: &Aig, lit: AigLit) -> bool {
    let first_and = 1 + aig.inputs.len() + aig.latches.len();
    let mut seen = BTreeSet::new();
    let mut pending = vec![lit.var() as usize];
    while let Some(var) = pending.pop() {
        if (1..=aig.inputs.len()).contains(&var) {
            return true;
        }
        if var >= first_and && seen.insert(var) {
            pending.extend(aig.ands[var - first_and].map(|l| l.var() as usize));
        }
    }
    false
}

/// The two sides of the equations above, as graphs without latches. Their
/// inputs are the inputs of the design and our registers.
fn obligations(source: &Aig, ours: &Ours) -> (Aig, Aig) {
    let state = ours.aig.latches.len();
    let mut left = Aig {
        inputs: ours.aig.inputs.clone(),
        ..Aig::default()
    };
    left.inputs
        .extend((0..state).map(|i| Some(format!("state_{i}"))));
    let free: Vec<AigLit> = (0..left.inputs.len())
        .map(|i| AigLit::new(left.input_var(i).expect("few variables")).expect("few variables"))
        .collect();
    let (inputs, s) = free.split_at(ours.aig.inputs.len());
    let mut right = left.clone();

    // The ports, by name. None may be left over on either side.
    let position = |list: &[Option<String>], name: &Option<String>| {
        let index = list.iter().position(|n| n == name);
        index.unwrap_or_else(|| panic!("only one side has the port {name:?}"))
    };
    assert_eq!(source.inputs.len(), inputs.len(), "inputs");
    let source_inputs: Vec<AigLit> = source
        .inputs
        .iter()
        .map(|name| inputs[position(&ours.aig.inputs, name)])
        .collect();
    let own = ours.aig.outputs.len() - ours.probes.len();
    let output_names = |outputs: &[AigOutput]| -> Vec<Option<String>> {
        outputs.iter().map(|o| o.name.clone()).collect()
    };
    let own_outputs = output_names(&ours.aig.outputs[..own]);
    assert_eq!(source.outputs.len(), own, "outputs");

    // h, for each register of the source.
    let h: Vec<AigLit> = source
        .latches
        .iter()
        .map(|latch| {
            let output = names(&latch.name).find_map(|n| ours.probes.get(n));
            let output = output.unwrap_or_else(|| panic!("we do not have {:?}", latch.name));
            let lit = ours.aig.outputs[*output].lit;
            assert!(
                !reads_input(&ours.aig, lit),
                "{:?} is not state",
                latch.name
            );
            lit
        })
        .collect();

    let vars = copy(&mut left, &ours.aig, inputs, s);
    let h_s: Vec<AigLit> = h.iter().map(|l| value(&vars, *l)).collect();
    let vars = copy(&mut left, source, &source_inputs, &h_s);
    let lits = source.outputs.iter().map(|o| o.lit);
    let lits = lits.chain(source.latches.iter().map(|l| l.next));
    let left_lits: Vec<AigLit> = lits.map(|l| value(&vars, l)).collect();

    let vars = copy(&mut right, &ours.aig, inputs, s);
    let mut right_lits: Vec<AigLit> = output_names(&source.outputs)
        .iter()
        .map(|name| value(&vars, ours.aig.outputs[position(&own_outputs, name)].lit))
        .collect();
    let next: Vec<AigLit> = ours
        .aig
        .latches
        .iter()
        .map(|l| value(&vars, l.next))
        .collect();
    // h does not read the inputs, so any value will do.
    let unused = vec![AigLit::FALSE; inputs.len()];
    let vars = copy(&mut right, &ours.aig, &unused, &next);
    right_lits.extend(h.iter().map(|l| value(&vars, *l)));

    for (aig, lits) in [(&mut left, left_lits), (&mut right, right_lits)] {
        let named = lits.into_iter().enumerate().map(|(i, lit)| AigOutput {
            lit,
            name: Some(format!("check_{i}")),
        });
        aig.outputs = named.collect();
    }
    (left, right)
}

/// Run the gate on `design`. It must also detect each of `bugs`, which are
/// changes to the RTL that we import, and the bug of gate G1.
fn gate(design: &str, bugs: &[(&str, &str)]) {
    let Some(tools) = Tools::find("g2", design) else {
        return;
    };
    let (source, is_async) = read_source(&tools, design);
    // R4 has the asynchronous reset. Without this, two empty sets could agree.
    assert_eq!(!is_async.is_empty(), design == "R4", "{is_async:?}");
    let wanted: BTreeSet<&str> = source.latches.iter().flat_map(|l| names(&l.name)).collect();
    let prove = |srcs: &Sources, options| {
        let ours = build(design, srcs, options, &wanted);
        assert_eq!(ours.is_async, is_async, "{design}: asynchronous resets");
        let (left, right) = obligations(&source, &ours);
        tools.write("left.aig", &left);
        tools.write("right.aig", &right);
        println!(
            "G2 {design}: {} registers in the source, {} in ours, {} equations",
            source.latches.len(),
            ours.aig.latches.len(),
            left.outputs.len()
        );
        tools.equivalent("left.aig", "right.aig")
    };
    let srcs = sources(design);
    for options in [SMALL, FAST] {
        assert!(prove(&srcs, options), "{design} ({options:?}) differs");
    }
    // Every one of these is wrong only in some state, or only after a clock
    // edge.
    for change in bugs.iter().copied().chain([mutation(design)]) {
        assert!(
            !prove(&mutate(srcs.clone(), change), SMALL),
            "{design}: the gate missed {change:?}"
        );
    }
}

#[test]
fn g2_r1() {
    gate("R1", &[("count <= '0", "count <= 8'd1")]);
}

#[test]
fn g2_r2() {
    gate("R2", &[("next = a ^ b", "next = a | b")]);
}

#[test]
fn g2_r3() {
    gate(
        "R3",
        &[
            ("mem[wr_ptr] <= wdata", "mem[rd_ptr] <= wdata"),
            ("rvalid <= do_pop", "rvalid <= pop"),
            ("rdata  <= mem[rd_ptr]", "rdata  <= mem[wr_ptr]"),
        ],
    );
}

#[test]
fn g2_r4() {
    gate(
        "R4",
        &[
            ("sync <= 2'b11", "sync <= 2'b01"),
            ("rx_s = sync[1]", "rx_s = sync[0]"),
        ],
    );
}

#[test]
fn g2_r5() {
    gate("R5", &[("regs[i] <= result", "regs[i] <= rs1_val")]);
}
