//! Gate G3: the Verilog netlist of each reference design R1–R5 is equivalent to
//! its source, for every input and every state.
//!
//! This is about the file that place and route gets. Yosys reads the source, and
//! it reads the netlist with the Verilog models of the cells that come with
//! sky130. Neither our importer, our reader of Liberty files, nor our lowering is
//! on that path:
//!
//! ```text
//! source ──Yosys──► graph ─────────────────────────────┐
//!    │                                                  ├─► equal?
//!    └─► import, synth, map, write ──► netlist.v ──Yosys──► graph
//!                                       cell models ──┘
//! ```
//!
//! **What is proved** is what `g2.rs` explains, with the flops of the netlist as
//! our state. The function `h`, from the state of the netlist to that of the
//! source, comes from our own IR before mapping. A wrong `h` can make the
//! proof fail, but cannot make it succeed for designs that differ.
//!
//! The other half of the gate is `map.rs`: with each cell replaced by its function
//! in our library, the netlist is equal to the graph before mapping. If both this
//! gate and that one fail, the mapping is wrong. If only this one does, look at
//! the written text, or for a cell whose Liberty function and Verilog model differ.
//!
//! **Who proves it.** ABC, which also chose the cells. So for R1–R4 the solver of
//! Yosys has to agree. It does not finish for R5 in a reasonable time.
//!
//! **What is assumed or checked in another way:**
//! - `flow/sky130_primitives.v` replaces the primitives in the models of flops and
//!   muxes, which Yosys cannot read.
//! - As in G2, asynchronous resets are treated as synchronous, and which registers
//!   have one is compared.
//! - All flops must have the clock of the design, and use its rising edge.
//!
//! With `REQUIRE_TOOLS=1` the gate fails when the tools are missing. By default
//! it is skipped, with a message.

mod common;

use std::collections::{BTreeSet, HashMap};

use common::equations::{Ours, build, copy, names, obligations, read_source, value};
use common::mapping::{CORNER, all, library, map_all};
use common::tools::{Tools, liberty_files};
use common::{SMALL, config, lower, sources};
use pliron::{builtin::op_interfaces::SymbolOpInterface, context::Context};
use pliron_circt::{
    netlist::{Abc, CellOp, write_verilog},
    synth::{Aig, AigLit, AigOutput, Latch},
};
use v_parser::driver::compile_sources;

/// A netlist as text, and its flops in the order of our registers.
struct Netlist {
    text: String,
    flops: Vec<String>,
}

fn write_netlist(tools: &Tools, design: &str) -> Netlist {
    let abc = Abc {
        program: tools.abc.clone().into(),
        liberty: liberty_files().expect("the library").join(CORNER),
    };
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let library = library(&mut ctx, &abc);
    let srcs = sources(design);
    let refs: Vec<(&str, &str)> = srcs.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let res = compile_sources(&mut ctx, &refs, &config(design));
    assert!(!res.has_errors, "{design}: {}", res.render_diagnostics());
    lower(&mut ctx, &res.modules, SMALL);
    let [module] = res.modules.as_slice() else {
        panic!("{design}: expected one flat module");
    };
    map_all(&mut ctx, module, &library, &abc);
    let text = write_verilog(&ctx, &[*module], &[], &[library]).expect("a netlist");
    let cells = library.cells(&ctx).into_iter();
    let flops: BTreeSet<String> = cells
        .filter(|c| c.flop(&ctx).is_some())
        .map(|c| c.get_symbol_name(&ctx).to_string())
        .collect();
    let instances = all::<CellOp>(&ctx, module).into_iter();
    let instances =
        instances.filter(|c| flops.contains(c.cell(&ctx).expect("a cell").cell.as_ref()));
    Netlist {
        flops: instances
            .map(|c| c.instance(&ctx).expect("a name"))
            .collect(),
        text,
    }
}

/// The netlist as Yosys reads it, and the flops with an asynchronous pin.
fn read_netlist(tools: &Tools, top: &str, text: &str) -> (Aig, BTreeSet<String>) {
    let models = liberty_files().expect("the library");
    let models = models.join("../verilog/sky130_fd_sc_hd.v");
    let flow = common::designs().join("../flow");
    std::fs::write(tools.dir.join("netlist.v"), text).expect("write the netlist");
    for file in ["netlist.aig", "async.txt"] {
        let _ = std::fs::remove_file(tools.dir.join(file));
    }
    let script = [
        // FUNCTIONAL selects the models without delays.
        format!(
            "read_verilog -DFUNCTIONAL -DUNIT_DELAY= {} {}",
            flow.join("sky130_primitives.v").display(),
            models.display()
        ),
        "read_verilog netlist.v".into(),
        format!("hierarchy -check -top {top}"),
        "proc; flatten; opt_clean".into(),
        "select -assert-none r:CLK_POLARITY=0".into(),
        // Every flop reads the clock itself.
        "select -assert-none t:$dff t:$adff %u w:clk %co1 %d".into(),
        "tee -q -o async.txt select -list t:$adff".into(),
        format!("techmap -map {}", flow.join("adff_to_sdff.v").display()),
        "dffunmap; formalff -clk2ff; delete -port w:clk".into(),
        "setundef -zero; techmap; setundef -zero; aigmap; opt_clean".into(),
        "write_aiger -symbols netlist.aig".into(),
    ];
    tools.run(&tools.yosys, &["-q", "-p"], &script.join("; "));
    let read = |file: &str| std::fs::read(tools.dir.join(file)).expect("Yosys writes the file");
    let aig = Aig::read(&read("netlist.aig")).expect("a file that Yosys wrote");
    let text = String::from_utf8(read("async.txt")).expect("UTF-8");
    // Such as `top/$flatten\count_reg_0.\dff0.$procdff$1106`.
    let is_async = text.lines().map(|line| {
        let name = line.strip_prefix(&format!("{top}/$flatten\\"));
        let name = name.and_then(|n| n.split_once(".\\dff0."));
        name.unwrap_or_else(|| panic!("not a flop: {line}"))
            .0
            .to_string()
    });
    (aig, is_async.collect())
}

/// `netlist` with the probes of `ours`, as functions of its flops. Its inputs and
/// latches take the order of `ours`.
fn with_probes(netlist: &Aig, flops: &[String], ours: &Ours) -> Ours {
    let state = ours.aig.latches.len();
    assert_eq!(netlist.latches.len(), state, "flops");
    assert_eq!(flops.len(), state, "flops");
    assert_eq!(netlist.inputs.len(), ours.aig.inputs.len(), "inputs");
    let mut joined = Aig {
        inputs: ours.aig.inputs.clone(),
        latches: ours.aig.latches.clone(),
        ..Aig::default()
    };
    let free: Vec<AigLit> = (1..=joined.inputs.len() + state)
        .map(|var| AigLit::new(var as u32).expect("few variables"))
        .collect();
    let (inputs, latches) = free.split_at(joined.inputs.len());

    let inputs_of_netlist: Vec<AigLit> = netlist
        .inputs
        .iter()
        .map(|name| {
            let index = ours.aig.inputs.iter().position(|n| n == name);
            inputs[index.unwrap_or_else(|| panic!("{name:?} is no input of ours"))]
        })
        .collect();
    let order: HashMap<&str, usize> = flops.iter().map(String::as_str).zip(0..).collect();
    let positions: Vec<usize> = netlist
        .latches
        .iter()
        .map(|latch| {
            let instance = names(&latch.name).find_map(|n| n.strip_suffix(".dff0.Q"));
            let index = instance.and_then(|i| order.get(i));
            *index.unwrap_or_else(|| panic!("{:?} is no flop of ours", latch.name))
        })
        .collect();
    let latches_of_netlist: Vec<AigLit> = positions.iter().map(|i| latches[*i]).collect();

    let vars = copy(
        &mut joined,
        netlist,
        &inputs_of_netlist,
        &latches_of_netlist,
    );
    for (latch, position) in netlist.latches.iter().zip(&positions) {
        joined.latches[*position] = Latch {
            next: value(&vars, latch.next),
            ..latch.clone()
        };
    }
    let output = |vars: &[AigLit], o: &AigOutput| AigOutput {
        lit: value(vars, o.lit),
        name: o.name.clone(),
    };
    joined.outputs = netlist.outputs.iter().map(|o| output(&vars, o)).collect();
    let own = joined.outputs.len();
    assert_eq!(own, ours.aig.outputs.len() - ours.probes.len(), "outputs");
    let vars = copy(&mut joined, &ours.aig, inputs, latches);
    let probes = ours.aig.outputs[own..].iter().map(|o| output(&vars, o));
    joined.outputs.extend(probes);
    Ours {
        aig: joined,
        probes: ours.probes.clone(),
        is_async: BTreeSet::new(),
    }
}

/// The latches that `lit` depends on, by their index.
fn support(aig: &Aig, lit: AigLit) -> BTreeSet<usize> {
    let first_latch = 1 + aig.inputs.len();
    let first_and = first_latch + aig.latches.len();
    let mut seen = BTreeSet::new();
    let mut pending = vec![lit.var() as usize];
    while let Some(var) = pending.pop() {
        if seen.insert(var) && var >= first_and {
            pending.extend(aig.ands[var - first_and].map(|l| l.var() as usize));
        }
    }
    let latches = seen.range(first_latch..first_and);
    latches.map(|var| var - first_latch).collect()
}

/// The flops that must have an asynchronous pin: those that hold a register of
/// the source with an asynchronous reset.
fn expected_async(
    source: &Aig,
    is_async: &BTreeSet<String>,
    ours: &Ours,
    flops: &[String],
) -> BTreeSet<String> {
    let (mut with, mut without) = (BTreeSet::new(), BTreeSet::new());
    for latch in &source.latches {
        let probe = names(&latch.name).find_map(|n| ours.probes.get(n));
        let probe = *probe.unwrap_or_else(|| panic!("we do not have {:?}", latch.name));
        // The list has words, and a latch is a bit.
        let word = |n: &str| n.split('[').next().unwrap_or(n).to_string();
        let set = if names(&latch.name).any(|n| is_async.contains(&word(n))) {
            &mut with
        } else {
            &mut without
        };
        let held = support(&ours.aig, ours.aig.outputs[probe].lit);
        set.extend(held.into_iter().map(|i| flops[i].clone()));
    }
    assert!(with.is_disjoint(&without), "a flop for both kinds of reset");
    with
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Equal,
    Differs,
    /// The registers with an asynchronous reset are not the same.
    OtherResets,
}

/// Run the gate on `design`. It must also detect each of `BUGS` in the netlist.
fn gate(design: &str) {
    let Some(tools) = Tools::find("g3", design) else {
        return;
    };
    let top = config(design).top.expect("top in config.toml");
    let (source, is_async) = read_source(&tools, design);
    assert_eq!(!is_async.is_empty(), design == "R4", "{is_async:?}");
    let wanted: BTreeSet<&str> = source.latches.iter().flat_map(|l| names(&l.name)).collect();
    let ours = build(design, &sources(design), SMALL, &wanted);
    let netlist = write_netlist(&tools, design);
    let expected = expected_async(&source, &is_async, &ours, &netlist.flops);

    let prove = |text: &str| {
        let (aig, is_async) = read_netlist(&tools, &top, text);
        if is_async != expected {
            return Verdict::OtherResets;
        }
        let (left, right) = obligations(&source, &with_probes(&aig, &netlist.flops, &ours));
        tools.write("left.aig", &left);
        tools.write("right.aig", &right);
        println!(
            "G3 {design}: {} registers in the source, {} flops ({} asynchronous), {} equations",
            source.latches.len(),
            aig.latches.len(),
            is_async.len(),
            left.outputs.len()
        );
        let equal = tools.equivalent("left.aig", "right.aig");
        if design != "R5" {
            let second = tools.equivalent_by_yosys("left.aig", "right.aig");
            assert_eq!(second, equal, "{design}: ABC and Yosys do not agree");
        }
        match equal {
            true => Verdict::Equal,
            false => Verdict::Differs,
        }
    };
    for (what, change) in BUGS {
        let wrong = change(&netlist.text);
        assert_ne!(wrong, netlist.text, "{design}: {what}");
        assert_eq!(prove(&wrong), Verdict::Differs, "{design}: {what}");
    }
    if design == "R4" {
        let wrong = wait_for_the_clock(&netlist.text);
        assert_eq!(prove(&wrong), Verdict::OtherResets);
    }
    // The last, so that its files are the ones that stay.
    assert_eq!(prove(&netlist.text), Verdict::Equal, "{design}");
}

type Change = fn(&str) -> String;

const BUGS: [(&str, Change); 3] = [
    ("another cell", |text| text.replacen("nand2_1", "nor2_1", 1)),
    ("two flops with exchanged inputs", |text| {
        let nets: Vec<String> = flop_lines(text).map(|l| net(l, "D")).collect();
        let first = &nets[0];
        let second = nets.iter().find(|n| *n != first).expect("another net");
        exchange(text, &format!(".D({first})"), &format!(".D({second})"))
    }),
    ("two flops with exchanged outputs", |text| {
        let nets: Vec<String> = flop_lines(text).map(|l| net(l, "Q")).collect();
        exchange(
            text,
            &format!(".Q({})", nets[0]),
            &format!(".Q({})", nets[1]),
        )
    }),
];

fn flop_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| l.contains("__df"))
}

/// The net on `pin` in this line.
fn net(line: &str, pin: &str) -> String {
    let (_, rest) = line.split_once(&format!(".{pin}(")).expect("the pin");
    rest.split_once(')').expect("its end").0.to_string()
}

fn exchange(text: &str, a: &str, b: &str) -> String {
    let text = text.replace(a, "\0").replace(b, a);
    text.replace('\0', b)
}

/// Give the first flop with an asynchronous reset to 0 a synchronous one. In a graph
/// these look the same.
fn wait_for_the_clock(text: &str) -> String {
    let line = flop_lines(text).find(|l| l.contains("__dfrtp_1 "));
    let line = line.expect("a flop with a reset to 0");
    let (d, reset, q) = (net(line, "D"), net(line, "RESET_B"), net(line, "Q"));
    let name = line.split_whitespace().nth(1).expect("a name");
    let new = format!(
        "  wire gated;\n  \
         sky130_fd_sc_hd__and2_1 gate (.A({d}), .B({reset}), .X(gated));\n  \
         sky130_fd_sc_hd__dfxtp_1 {name} (.CLK(clk), .D(gated), .Q({q}));"
    );
    text.replace(line, &new)
}

#[test]
fn g3_r1() {
    gate("R1");
}

#[test]
fn g3_r2() {
    gate("R2");
}

#[test]
fn g3_r3() {
    gate("R3");
}

#[test]
fn g3_r4() {
    gate("R4");
}

#[test]
fn g3_r5() {
    gate("R5");
}
