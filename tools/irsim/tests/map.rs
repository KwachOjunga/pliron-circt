//! Mapping R1–R5 to the cells of `sky130_fd_sc_hd` with the pinned ABC
//! (`make tools`).
//!
//! For each design:
//!
//! - all combinational logic becomes cells, none of them one that must not be
//!   used, and the registers stay;
//! - with each cell replaced by its function, ABC proves the module equal to
//!   the one before mapping, and finds a cell that was exchanged.
//!
//! So this also checks that the bridge connects the pins as ABC meant. The full
//! gate for this step is G3, which will compare with the Verilog as well.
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
    context::Context,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    r#type::Typed,
    utils::apint::APInt,
    value::Value,
};
use pliron_circt::{
    hw::{ConstantOp, ModuleOp},
    netlist::{
        Abc, CellOp, CellRefAttr, LibraryOp, NetlistForm, TieOp, check_netlist, map_with_abc,
        read_liberty,
    },
    seq::{CompRegOp, FirRegOp},
    synth::{Aig, AndInvOp, InitialState, lower_to_strict_aig, module_to_aig},
};
use v_parser::driver::compile_sources;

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

fn registers(ctx: &Context, module: &ModuleOp) -> usize {
    all::<CompRegOp>(ctx, module).len() + all::<FirRegOp>(ctx, module).len()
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

/// Replace each cell by its function, and each tie by a constant.
fn expand(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp) {
    let cells = library.cells(ctx).into_iter();
    let definitions: HashMap<_, _> = cells.map(|c| (c.get_symbol_name(ctx), c)).collect();
    for cell in all::<CellOp>(ctx, module) {
        let op = cell.get_operation();
        let def = definitions[&cell.cell(ctx).expect("a cell").cell];
        let function = def.function(ctx).expect("a function");
        let arguments: Vec<Value> = function.deref(ctx).arguments().collect();
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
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
        for (old, new) in cell.results(ctx).into_iter().zip(def.yielded(ctx)) {
            old.replace_all_uses_with(ctx, &values[&new]);
        }
        Operation::erase(op, ctx);
    }
    for tie in all::<TieOp>(ctx, module) {
        let value = tie.value(ctx).expect("a value");
        let i1 = IntegerType::get(ctx, 1, Signedness::Signless);
        let bit = APInt::from_u8(value.into(), NonZero::new(1).expect("a width"));
        let constant = ConstantOp::new(ctx, IntegerAttr::new(i1, bit));
        constant
            .get_operation()
            .insert_before(ctx, tie.get_operation());
        tie.result(ctx)
            .replace_all_uses_with(ctx, &constant.result(ctx));
        Operation::erase(tie.get_operation(), ctx);
    }
}

fn graph(ctx: &Context, module: &ModuleOp) -> Aig {
    module_to_aig(ctx, module, InitialState::Unknown).expect("export")
}

/// The graph of a mapped module, which this takes apart.
fn expanded(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp) -> Aig {
    expand(ctx, module, library);
    lower_to_strict_aig(ctx, module.get_body(ctx)).expect("strict AIG");
    graph(ctx, module)
}

fn check(design: &str) {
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
        let module = import(&mut ctx, design);
        let source = graph(&ctx, &module);
        let before = registers(&ctx, &module);
        let count = map_with_abc(&mut ctx, &module, &library, &abc).expect("map");

        check_netlist(&ctx, &module, &[library], NetlistForm::Partial).expect("a netlist");
        assert!(all::<AndInvOp>(&ctx, &module).is_empty(), "{design}");
        assert_eq!(registers(&ctx, &module), before, "{design}");
        let used = histogram(&ctx, &module);
        assert_eq!(used.values().sum::<usize>(), count, "{design}");
        for cell in used.keys() {
            let def = library.cell(&ctx, cell).expect("a cell of the library");
            assert!(!def.is_dont_use(&ctx), "{design}: {cell}");
        }
        if wrong {
            exchange(&ctx, &module);
        } else {
            let ties = all::<TieOp>(&ctx, &module).len();
            println!(
                "{design}: {} ANDs, {count} cells of {} kinds, {ties} ties, {before} registers",
                source.ands.len(),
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
        map_with_abc(&mut ctx, &module, &library, &abc).expect("map");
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
