//! Mapping R1–R5 to the cells of `sky130_fd_sc_hd` with the pinned ABC
//! (`make tools`).
//!
//! For each design:
//!
//! - all combinational logic becomes cells, and each register bit a flop, none
//!   of them a cell that must not be used;
//! - a bit has an asynchronous reset in the netlist exactly if it has one in the
//!   source, and to the same value;
//! - constants have tie cells, no net but the clock has more than 16 readers, and
//!   the module counts as fully mapped;
//! - its Verilog netlist passes the lint of Verilator with the models of the
//!   cells, and one with a wrong pin does not;
//! - with each cell replaced by its function, ABC proves the module equal to
//!   the one before mapping, and finds a cell that was exchanged.
//!
//! ABC sees a reset as logic, so the proof covers its polarity and its value, and
//! the count covers whether it waits for the clock. The full gate for this step
//! is G3, which will compare with the Verilog as well.
//!
//! With `REQUIRE_TOOLS=1` the test fails when the tools are missing. By
//! default it is skipped, with a message.

mod common;

use std::{
    collections::{BTreeMap, HashMap},
    num::NonZero,
};

use common::tools::{Tools, liberty_files};
use common::{SMALL, config, lower, sources};
use pliron::{
    builtin::{
        attributes::IntegerAttr,
        op_interfaces::SymbolOpInterface,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    r#type::Typed,
    utils::apint::APInt,
    value::Value,
};
use pliron_circt::{
    comb::ExtractOp,
    hw::{ConstantOp, ModuleOp},
    netlist::{
        Abc, ActiveLevel, CellDefOp, CellOp, CellRefAttr, FlopAttr, LibraryOp, NetlistForm,
        PinKind, TieOp, buffer_fanout, check_netlist, map_registers, map_ties, map_with_abc,
        read_liberty, write_verilog,
    },
    seq::{ClockType, CompRegOp, FirRegOp, FromResetOp, ToResetOp},
    synth::{Aig, AndInvOp, InitialState, lower_sync_resets, lower_to_strict_aig, module_to_aig},
};
use v_parser::{driver::compile_sources, link::DesignConfig};

const LIBRARY: &str = "sky130_fd_sc_hd";
const CORNER: &str = "sky130_fd_sc_hd__tt_025C_1v80.lib";
const DONT_USE: &str = include_str!("../../../flow/sky130_fd_sc_hd.dont_use");

/// The library, with the cells marked that the flow must not use.
fn library(ctx: &mut Context, abc: &Abc) -> LibraryOp {
    let text = std::fs::read_to_string(&abc.liberty).expect("the Liberty file");
    let name = LIBRARY.try_into().expect("a name");
    let library = read_liberty(ctx, name, &text).expect("a library").library;
    for name in DONT_USE.lines().filter(|l| !l.starts_with('#')) {
        library.mark_dont_use(ctx, name).expect("a cell");
    }
    library
}

/// Import `design` as a strict AIG.
fn import(ctx: &mut Context, design: &str) -> ModuleOp {
    let srcs = sources(design);
    let refs: Vec<(&str, &str)> = srcs.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let res = compile_sources(ctx, &refs, &config(design));
    assert!(!res.has_errors, "{design}: {}", res.render_diagnostics());
    lower(ctx, &res.modules, SMALL);
    let [module] = res.modules.as_slice() else {
        panic!("{design}: expected one flat module");
    };
    *module
}

fn all<T: Op>(ctx: &Context, module: &ModuleOp) -> Vec<T> {
    let body = module.get_body(ctx).deref(ctx);
    let ops = body.iter(ctx);
    ops.filter_map(|op| Operation::get_op::<T>(op, ctx))
        .collect()
}

/// The number of register bits without an asynchronous reset, with one to 0, and
/// with one to 1.
type Bits = [usize; 3];

fn register_bits(ctx: &Context, module: &ModuleOp) -> Bits {
    let width = |v: Value| {
        v.get_type(ctx)
            .deref(ctx)
            .downcast_ref::<IntegerType>()
            .expect("bits")
            .width()
    };
    let mut bits = [0; 3];
    for reg in all::<CompRegOp>(ctx, module) {
        bits[0] += width(reg.result(ctx)) as usize;
    }
    for reg in all::<FirRegOp>(ctx, module) {
        let width = width(reg.result(ctx)) as usize;
        if !reg.is_async_reset(ctx).expect("a kind") {
            bits[0] += width;
            continue;
        }
        let value = reg.reset_value(ctx).defining_op().expect("a constant");
        let value = Operation::get_op::<ConstantOp>(value, ctx).expect("a constant");
        let value = value
            .get_attr_value(ctx)
            .expect("a value")
            .value()
            .to_u128();
        assert!(width <= 128);
        let ones = value.count_ones() as usize;
        bits[1] += width - ones;
        bits[2] += ones;
    }
    bits
}

/// The same for the flops of a netlist.
fn flop_bits(ctx: &Context, module: &ModuleOp, library: &LibraryOp) -> Bits {
    let mut bits = [0; 3];
    for cell in all::<CellOp>(ctx, module) {
        let name: String = cell.cell(ctx).expect("a cell").cell.into();
        let def = library.cell(ctx, &name).expect("a cell of the library");
        if let Some(flop) = def.flop(ctx) {
            let kind = match (flop.clear, flop.preset) {
                (None, None) => 0,
                (Some(_), None) => 1,
                (None, Some(_)) => 2,
                both => panic!("{both:?}"),
            };
            bits[kind] += 1;
        }
    }
    bits
}

/// The most readers of a net that is not a clock. A bit of a word is a net of its
/// own, and a reset read as data is the same net.
fn worst_fanout(ctx: &Context, module: &ModuleOp) -> usize {
    let source = |mut v: Value| {
        while let Some(op) = v.defining_op().filter(|op| {
            Operation::is_op::<FromResetOp>(*op, ctx) || Operation::is_op::<ToResetOp>(*op, ctx)
        }) {
            v = op.deref(ctx).get_operand(0);
        }
        let extract = v.defining_op();
        let extract = extract.and_then(|op| Operation::get_op::<ExtractOp>(op, ctx));
        extract.map_or((v, None), |e| (e.val(ctx), e.low_bit(ctx).ok()))
    };
    let clock = ClockType::get(ctx).into();
    let mut readers: Vec<((Value, Option<IntegerAttr>), usize)> = Vec::new();
    let mut index = HashMap::new();
    for op in module.get_body(ctx).deref(ctx).iter(ctx) {
        if Operation::is_op::<ExtractOp>(op, ctx)
            || Operation::is_op::<FromResetOp>(op, ctx)
            || Operation::is_op::<ToResetOp>(op, ctx)
        {
            continue;
        }
        for v in op
            .deref(ctx)
            .operands()
            .filter(|v| v.get_type(ctx) != clock)
        {
            let net = source(v);
            let at = *index.entry(net.clone()).or_insert_with(|| {
                readers.push((net, 0));
                readers.len() - 1
            });
            readers[at].1 += 1;
        }
    }
    readers.into_iter().map(|(_, n)| n).max().unwrap_or(0)
}

/// How often each cell is used.
fn histogram(ctx: &Context, module: &ModuleOp) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for cell in all::<CellOp>(ctx, module) {
        let name: String = cell.cell(ctx).expect("a cell").cell.into();
        *counts.entry(name).or_default() += 1;
    }
    counts
}

/// Replace each cell by its function, with a register for the state of a flop, and
/// each tie by a constant.
fn expand(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp) {
    let cells = library.cells(ctx).into_iter();
    let definitions: HashMap<_, _> = cells.map(|c| (c.get_symbol_name(ctx), c)).collect();
    for cell in all::<CellOp>(ctx, module) {
        let op = cell.get_operation();
        let def = definitions[&cell.cell(ctx).expect("a cell").cell];
        let function = def.function(ctx).expect("a function");
        let arguments: Vec<Value> = function.deref(ctx).arguments().collect();
        let mut operands: Vec<Value> = op.deref(ctx).operands().collect();
        let state = def.flop(ctx).map(|flop| {
            let (q, d) = register(ctx, op, &def, &flop, &operands);
            operands = vec![d, q];
            q
        });
        assert_eq!(arguments.len(), operands.len());
        let mut values: HashMap<Value, Value> = arguments.into_iter().zip(operands).collect();
        let parts: Vec<_> = function.deref(ctx).iter(ctx).collect();
        for part in parts {
            if let Some(node) = Operation::get_op::<AndInvOp>(part, ctx) {
                let literals = node.literals(ctx).expect("literals");
                let literals: Vec<_> = literals.iter().map(|(v, i)| (values[v], *i)).collect();
                let ty = node.result(ctx).get_type(ctx);
                let copy = AndInvOp::new(ctx, &literals, ty);
                copy.get_operation().insert_before(ctx, op);
                values.insert(node.result(ctx), copy.result(ctx));
            } else if let Some(constant) = Operation::get_op::<ConstantOp>(part, ctx) {
                let value = constant.get_attr_value(ctx).expect("a value").clone();
                let copy = ConstantOp::new(ctx, value);
                copy.get_operation().insert_before(ctx, op);
                values.insert(constant.result(ctx), copy.result(ctx));
            }
        }
        let yielded: Vec<Value> = def.yielded(ctx).iter().map(|v| values[v]).collect();
        if let Some(q) = state {
            // The function is the next state. The first output shows the state.
            let register = q.defining_op().expect("a register");
            Operation::replace_operand(register, ctx, 1, yielded[0]);
            cell.results(ctx)[0].replace_all_uses_with(ctx, &q);
        } else {
            for (old, new) in cell.results(ctx).into_iter().zip(yielded) {
                old.replace_all_uses_with(ctx, &new);
            }
        }
        Operation::erase(op, ctx);
    }
    for tie in all::<TieOp>(ctx, module) {
        let value = tie.value(ctx).expect("a value");
        let constant = bit(ctx, value);
        constant
            .get_operation()
            .insert_before(ctx, tie.get_operation());
        tie.result(ctx)
            .replace_all_uses_with(ctx, &constant.result(ctx));
        Operation::erase(tie.get_operation(), ctx);
    }
}

/// Make a register for the state of the flop `op`, whose nets are `nets`. Returns
/// its result and the net on the data pin, which is also its input for now.
fn register(
    ctx: &mut Context,
    op: Ptr<Operation>,
    def: &CellDefOp,
    flop: &FlopAttr,
    nets: &[Value],
) -> (Value, Value) {
    let pins = def.inputs(ctx).expect("pins");
    let net = |kind: &[PinKind]| {
        let index = pins.iter().position(|p| kind.contains(&p.kind));
        index.map(|i| nets[i])
    };
    let clock = net(&[PinKind::Clock]).expect("a clock");
    let data = net(&[PinKind::Data]).expect("data");
    let i1 = data.get_type(ctx);
    let (pin, value) = match (&flop.clear, &flop.preset) {
        (Some(pin), None) => (Some(pin), false),
        (None, Some(pin)) => (Some(pin), true),
        _ => (None, false),
    };
    let register = if let Some(pin) = pin {
        let reset = net(&[PinKind::AsyncReset, PinKind::AsyncSet]).expect("a reset");
        let polarity = match pin.active {
            ActiveLevel::High => "active_high",
            ActiveLevel::Low => "active_low",
        };
        let value = bit(ctx, value);
        value.get_operation().insert_before(ctx, op);
        let value = value.result(ctx);
        let polarity = polarity.to_string();
        FirRegOp::new(ctx, clock, data, reset, value, i1, true, polarity).get_operation()
    } else {
        CompRegOp::new(ctx, clock, data, i1).get_operation()
    };
    register.insert_before(ctx, op);
    (register.deref(ctx).get_result(0), data)
}

fn bit(ctx: &mut Context, value: bool) -> ConstantOp {
    let i1 = IntegerType::get(ctx, 1, Signedness::Signless);
    let bit = APInt::from_u8(value.into(), NonZero::new(1).expect("a width"));
    ConstantOp::new(ctx, IntegerAttr::new(i1, bit))
}

/// The graph of `module`, whose latches are named by their order. Mapping keeps
/// the order, but not the names.
fn graph(ctx: &Context, module: &ModuleOp) -> Aig {
    let mut aig = module_to_aig(ctx, module, InitialState::Unknown).expect("export");
    for (index, latch) in aig.latches.iter_mut().enumerate() {
        latch.name = Some(format!("latch_{index}"));
    }
    aig
}

/// The graph of a mapped module, which this takes apart.
fn expanded(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp) -> Aig {
    expand(ctx, module, library);
    lower_to_strict_aig(ctx, module.get_body(ctx)).expect("strict AIG");
    graph(ctx, module)
}

/// How many cells each step makes.
#[derive(Debug)]
struct Counts {
    logic: usize,
    flops: usize,
    ties: usize,
    buffers: usize,
}

const MAX_FANOUT: usize = 16;

/// Take a module from a strict AIG to a fully mapped netlist.
fn map_all(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp, abc: &Abc) -> Counts {
    let body = module.get_body(ctx);
    lower_sync_resets(ctx, body).expect("synchronous resets");
    lower_to_strict_aig(ctx, body).expect("strict AIG");
    let logic = map_with_abc(ctx, module, library, abc).expect("map the logic");
    let flops = map_registers(ctx, module, library).expect("map the registers");
    let ties = map_ties(ctx, module, library).expect("map the constants");
    let buffer = format!("{LIBRARY}__buf_4");
    let buffers = buffer_fanout(ctx, module, library, &buffer, MAX_FANOUT).expect("buffer");
    Counts {
        logic,
        flops,
        ties,
        buffers,
    }
}

fn check(design: &str) {
    check_module(design, |ctx| import(ctx, design));
}

fn check_module(design: &str, import: impl Fn(&mut Context) -> ModuleOp + Sync) {
    let (Some(tools), Some(lib)) = (Tools::find("map", design), liberty_files()) else {
        return;
    };
    let abc = Abc {
        program: tools.abc.clone().into(),
        liberty: lib.join(CORNER),
    };
    let map = |wrong: bool| {
        let mut ctx = Context::new();
        pliron_circt::register_all(&mut ctx);
        let library = library(&mut ctx, &abc);
        let module = import(&mut ctx);
        let source = graph(&ctx, &module);
        let bits = register_bits(&ctx, &module);
        let counts = map_all(&mut ctx, &module, &library, &abc);

        check_netlist(&ctx, &module, &[library], NetlistForm::Mapped).expect("fully mapped");
        assert!(worst_fanout(&ctx, &module) <= MAX_FANOUT, "{design}");
        assert!(all::<AndInvOp>(&ctx, &module).is_empty(), "{design}");
        assert!(all::<CompRegOp>(&ctx, &module).is_empty(), "{design}");
        assert!(all::<FirRegOp>(&ctx, &module).is_empty(), "{design}");
        assert_eq!(flop_bits(&ctx, &module, &library), bits, "{design}");
        assert_eq!(bits.iter().sum::<usize>(), counts.flops, "{design}");
        let used = histogram(&ctx, &module);
        // An inverter on a reset is in no count.
        let cells = used.values().sum::<usize>();
        let counted = counts.logic + counts.flops + counts.buffers;
        assert!(cells == counted || cells == counted + 1, "{design}");
        assert_eq!(all::<TieOp>(&ctx, &module).len(), counts.ties, "{design}");
        if !wrong {
            let netlist = write_verilog(&ctx, &[module], &[], &[library]).expect("a netlist");
            check_verilog(
                &tools,
                module.get_symbol_name(&ctx).as_ref(),
                &netlist,
                &used,
            );
        }
        for cell in used.keys() {
            let def = library.cell(&ctx, cell).expect("a cell of the library");
            assert!(!def.is_dont_use(&ctx), "{design}: {cell}");
        }
        if wrong {
            exchange(&ctx, &module);
        } else {
            println!(
                "{design}: {} ANDs, {counts:?}, async resets to 0 and 1: {:?}, {} kinds of cell",
                source.ands.len(),
                &bits[1..],
                used.len()
            );
        }
        (source, expanded(&mut ctx, &module, &library))
    };
    // Each has its own context, so they can run at the same time.
    let ((source, mapped), (_, wrong)) = std::thread::scope(|scope| {
        let wrong = scope.spawn(|| map(true));
        (map(false), wrong.join().expect("the wrong netlist"))
    });
    tools.write("source.aig", &source);
    tools.write("mapped.aig", &mapped);
    assert!(tools.equivalent("source.aig", "mapped.aig"), "{design}");
    tools.write("wrong.aig", &wrong);
    assert!(!tools.equivalent("source.aig", "wrong.aig"), "{design}");
}

/// Check the text of a netlist: it is only structure, it has the cells of the
/// module, and Verilator accepts it with their models.
fn check_verilog(tools: &Tools, top: &str, netlist: &str, cells: &BTreeMap<String, usize>) {
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    let body = netlist.lines().skip_while(|l| *l != ");").skip(1);
    for line in body.filter(|l| *l != "endmodule") {
        match line.split_whitespace().next().expect("a word") {
            "wire" | "assign" => {}
            cell if cell.starts_with(LIBRARY) => *found.entry(cell.to_string()).or_default() += 1,
            _ => panic!("{top}: {line}"),
        }
    }
    // The ties are counted apart.
    found.remove(&format!("{LIBRARY}__conb_1"));
    assert_eq!(&found, cells, "{top}");

    let models = liberty_files().expect("the library").join("../verilog");
    let file = tools.dir.join(format!("{top}.v"));
    let wrong = netlist.replacen("(.A(", "(.Z(", 1);
    assert_ne!(wrong, netlist, "{top}: no pin to change");
    std::fs::write(&file, wrong).expect("write the netlist");
    assert!(tools.lint(top, &models).contains("PINNOTFOUND"), "{top}");
    std::fs::write(&file, netlist).expect("write the netlist");
    assert_eq!(tools.lint(top, &models), "", "{top}");
}

/// Make the first NAND a NOR, which has the same pins.
fn exchange(ctx: &Context, module: &ModuleOp) {
    let reference = |kind: &str| CellRefAttr {
        library: LIBRARY.try_into().expect("a name"),
        cell: format!("{LIBRARY}__{kind}")
            .as_str()
            .try_into()
            .expect("a name"),
    };
    let nand = reference("nand2_1");
    let cells = all::<CellOp>(ctx, module).into_iter();
    let mut nands = cells.filter(|c| c.cell(ctx).expect("a cell") == nand);
    let cell = nands.next().expect("a nand2_1");
    cell.set_attr_cell(ctx, reference("nor2_1"));
}

#[test]
fn r1() {
    check("R1");
}

#[test]
fn r2() {
    check("R2");
}

#[test]
fn r3() {
    check("R3");
}

#[test]
fn r4() {
    check("R4");
}

#[test]
fn r5() {
    check("R5");
}

/// A register whose reset is asynchronous and active high, with a value that has
/// both bits. The flops of sky130 have pins that are active low, so this needs an
/// inverter and both kinds of flop. The inverter drives 40 flops, which is too
/// many, and one output is constant. None of R1–R5 needs all of this.
#[test]
fn an_inverted_reset_and_constants() {
    let source = "module mixed(input logic clk, input logic rst, input logic [39:0] d,
                               output logic [39:0] q, output logic [3:0] id);
          assign id = 4'b1010;
          always_ff @(posedge clk or posedge rst)
            if (rst) q <= 40'h6; else q <= ~(d & q);
        endmodule";
    let config = DesignConfig {
        reset: Some("rst".into()),
        reset_async: Some(true),
        reset_active_low: Some(false),
        top: Some("mixed".into()),
        clock: Some("clk".into()),
    };
    check_module("mixed", |ctx| {
        let res = compile_sources(ctx, &[("mixed.sv", source)], &config);
        assert!(!res.has_errors, "{}", res.render_diagnostics());
        lower(ctx, &res.modules, SMALL);
        assert_eq!(register_bits(ctx, &res.modules[0]), [0, 38, 2]);
        res.modules[0]
    });
}

/// ABC does choose other cells when the library says not to use the ones that
/// it would take.
#[test]
fn excluded_cells_are_not_chosen() {
    let (Some(tools), Some(lib)) = (Tools::find("map", "excluded"), liberty_files()) else {
        return;
    };
    let abc = Abc {
        program: tools.abc.into(),
        liberty: lib.join(CORNER),
    };
    let map = |excluded: &[&String]| {
        let mut ctx = Context::new();
        pliron_circt::register_all(&mut ctx);
        let library = library(&mut ctx, &abc);
        for cell in excluded {
            library.mark_dont_use(&ctx, cell).expect("a cell");
        }
        let module = import(&mut ctx, "R1");
        map_all(&mut ctx, &module, &library, &abc);
        histogram(&ctx, &module)
    };
    let first = map(&[]);
    let excluded: Vec<&String> = first.keys().collect();
    let second = map(&excluded);
    assert!(!second.is_empty());
    for cell in excluded {
        assert!(!second.contains_key(cell), "{cell}");
    }
}
