//! The proof that a Verilog netlist equals the source of its design, for gate G3 and
//! for what place and route makes of a netlist. `g3.rs` explains it.

use std::collections::{BTreeSet, HashMap};

use super::equations::{Ours, build, copy, names, obligations, read_source, value};
use super::mapping::{Mapper, all, mapped};
use super::tools::{Tools, liberty_files};
use super::{SMALL, config, designs, sources};
use pliron::{builtin::op_interfaces::SymbolOpInterface, context::Context};
use pliron_circt::{
    netlist::{CellOp, write_verilog},
    synth::{Aig, AigLit, AigOutput, Latch},
};

/// A netlist as text, and its flops in the order of our registers.
struct Netlist {
    text: String,
    flops: Vec<String>,
}

fn write_netlist(tools: &Tools, design: &str, mapper: Mapper) -> Netlist {
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let (module, library) = mapped(&mut ctx, tools, design, mapper);
    let text = write_verilog(&ctx, &[module], &[], &[library]).expect("a netlist");
    let cells = library.cells(&ctx).into_iter();
    let flops: BTreeSet<String> = cells
        .filter(|c| c.flop(&ctx).is_some())
        .map(|c| c.get_symbol_name(&ctx).to_string())
        .collect();
    let instances = all::<CellOp>(&ctx, &module).into_iter();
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
    let flow = designs().join("../flow");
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
pub enum Verdict {
    Equal,
    Differs,
    /// The registers with an asynchronous reset are not the same.
    OtherResets,
}

/// What a netlist of one design has to be equal to.
pub struct Proof<'a> {
    tools: &'a Tools,
    design: &'a str,
    top: String,
    source: Aig,
    ours: Ours,
    /// The netlist that we write.
    pub text: String,
    flops: Vec<String>,
    is_async: BTreeSet<String>,
}

impl<'a> Proof<'a> {
    pub fn new(tools: &'a Tools, design: &'a str, mapper: Mapper) -> Self {
        let (source, is_async) = read_source(tools, design);
        assert_eq!(!is_async.is_empty(), design == "R4", "{is_async:?}");
        let wanted: BTreeSet<&str> = source.latches.iter().flat_map(|l| names(&l.name)).collect();
        let ours = build(design, &sources(design), SMALL, &wanted);
        let Netlist { text, flops } = write_netlist(tools, design, mapper);
        let is_async = expected_async(&source, &is_async, &ours, &flops);
        Proof {
            tools,
            design,
            top: config(design).top.expect("top in config.toml"),
            source,
            ours,
            text,
            flops,
            is_async,
        }
    }

    /// Compare `text`, a netlist with the same flops, with the source.
    pub fn prove(&self, text: &str) -> Verdict {
        let (tools, design) = (self.tools, self.design);
        let (aig, is_async) = read_netlist(tools, &self.top, text);
        if is_async != self.is_async {
            return Verdict::OtherResets;
        }
        let ours = with_probes(&aig, &self.flops, &self.ours);
        let (left, right) = obligations(&self.source, &ours);
        tools.write("left.aig", &left);
        tools.write("right.aig", &right);
        println!(
            "G3 {design}: {} registers in the source, {} flops ({} asynchronous), {} equations",
            self.source.latches.len(),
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
    }
}
