//! Mapping R1–R5 to the cells of `sky130_fd_sc_hd`, with the pinned ABC
//! (`make tools`) and with `map_for_area` and
//! `map_for_delay`.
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
//! the count covers whether it waits for the clock. This is one half of gate G3.
//! The other, `g3.rs`, compares the written Verilog with the source.
//!
//! With `REQUIRE_TOOLS=1` the test fails when the tools are missing. By
//! default it is skipped, with a message.

mod common;

use std::collections::{BTreeMap, HashMap};

use common::mapping::{
    CORNER, Counts, LIBRARY, MAX_FANOUT, Mapper, all, area, definition, library, map_all,
};
use common::tools::{Tools, liberty_files};
use common::{SMALL, config, lower, sources};
use pliron::{
    builtin::{attributes::IntegerAttr, op_interfaces::SymbolOpInterface, types::IntegerType},
    context::Context,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    r#type::Typed,
    value::Value,
};
use pliron_circt::{
    comb::ExtractOp,
    hw::{ConstantOp, ModuleOp},
    netlist::{
        Abc, CellOp, CellRefAttr, ClockPeriod, LibraryOp, NetlistForm, TieOp, Timing,
        check_netlist, expand_cells, write_sdc, write_verilog,
    },
    seq::{ClockGateOp, ClockType, CompRegOp, FirRegOp, FromResetOp, ToResetOp},
    synth::{Aig, AndInvOp, InitialState, lower_to_strict_aig, module_to_aig},
};
use v_parser::{driver::compile_sources, link::DesignConfig};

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
        if let Some(flop) = definition(ctx, library, &cell).flop(ctx) {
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
    expand_cells(ctx, module, &[*library]).expect("expand the cells");
    lower_to_strict_aig(ctx, module.get_body(ctx)).expect("strict AIG");
    graph(ctx, module)
}

fn check(design: &str) {
    check_module(design, |ctx| import(ctx, design));
}

fn check_module(design: &str, import: impl Fn(&mut Context) -> ModuleOp + Sync) {
    for mapper in [Mapper::Abc, Mapper::Own, Mapper::OwnDelay] {
        let counts = check_mapper(design, mapper, &import, &|_| true);
        // A multiplexer of complex gates is smaller than what an enable adds to a flop.
        assert!(counts.is_none_or(|c| c.enables == 0), "{design}");
    }
}

/// With only simple gates, flops with an enable are worth it. R3 has 16 words of 8 bits.
#[test]
fn r3_with_enables() {
    let simple = |cell: &str| {
        let kinds = [
            "nand2_", "nor2_", "inv_", "buf_", "conb_", "dfxtp_", "edfxtp_",
        ];
        let name = cell.trim_start_matches(LIBRARY).trim_start_matches('_');
        kinds.iter().any(|kind| name.starts_with(kind))
    };
    for mapper in [Mapper::Own, Mapper::OwnDelay] {
        let counts = check_mapper("R3-enables", mapper, &|ctx| import(ctx, "R3"), &simple);
        assert!(counts.is_none_or(|c| c.enables == 128));
    }
}

/// Check what `mapper` makes of a design with the cells for which `may_use` holds. Returns
/// `None` without the tools.
fn check_mapper(
    design: &str,
    mapper: Mapper,
    import: &(impl Fn(&mut Context) -> ModuleOp + Sync),
    may_use: &(impl Fn(&str) -> bool + Sync),
) -> Option<Counts> {
    let (Some(tools), Some(lib)) = (Tools::find("map", design), liberty_files()) else {
        return None;
    };
    let abc = Abc {
        program: tools.abc.clone().into(),
        liberty: lib.join(CORNER),
    };
    let map = |wrong: bool| {
        let mut ctx = Context::new();
        pliron_circt::register_all(&mut ctx);
        let library = library(&mut ctx, &abc);
        for cell in library.cells(&ctx) {
            let name = cell.get_symbol_name(&ctx).to_string();
            if !may_use(&name) {
                library.mark_dont_use(&ctx, &name).expect("a cell");
            }
        }
        let module = import(&mut ctx);
        let source = graph(&ctx, &module);
        let bits = register_bits(&ctx, &module);
        let counts = map_all(&mut ctx, &module, &library, &abc, mapper);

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
        let counted = counts.logic + counts.flops + counts.buffers + counts.clock_gates;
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
                "{design}, {mapper:?}: {} ANDs, area {:.1}, {counts:?}, async resets to 0 and 1: \
                 {:?}, {} kinds of cell",
                source.ands.len(),
                area(&ctx, &module, &library),
                &bits[1..],
                used.len()
            );
        }
        (source, expanded(&mut ctx, &module, &library), counts)
    };
    // Each has its own context, so they can run at the same time.
    let ((source, mapped, counts), (_, wrong, _)) = std::thread::scope(|scope| {
        let wrong = scope.spawn(|| map(true));
        (map(false), wrong.join().expect("the wrong netlist"))
    });
    tools.write("source.aig", &source);
    tools.write("mapped.aig", &mapped);
    assert!(tools.equivalent("source.aig", "mapped.aig"), "{design}");
    tools.write("wrong.aig", &wrong);
    assert!(!tools.equivalent("source.aig", "wrong.aig"), "{design}");
    Some(counts)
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
        clock_period_ps: None,
    };
    check_module("mixed", |ctx| {
        let res = compile_sources(ctx, &[("mixed.sv", source)], &config);
        assert!(!res.has_errors, "{}", res.render_diagnostics());
        lower(ctx, &res.modules, SMALL);
        assert_eq!(register_bits(ctx, &res.modules[0]), [0, 38, 2]);
        res.modules[0]
    });
}

/// None of R1–R5 has a clock gate. The register keeps its value while the gate is off, so
/// the cell must stay on the clock through every step.
#[test]
fn a_clock_gate_goes_through_the_flow() {
    let source = "module gated(input logic clk, input logic en, input logic [39:0] d,
                               output logic [39:0] q, output logic busy);
          assign busy = en;
          always_ff @(posedge clk) q <= d ^ q;
        endmodule";
    let config = DesignConfig {
        top: Some("gated".into()),
        clock: Some("clk".into()),
        ..DesignConfig::default()
    };
    let (Some(tools), Some(lib)) = (Tools::find("map", "gated"), liberty_files()) else {
        return;
    };
    let abc = Abc {
        program: tools.abc.clone().into(),
        liberty: lib.join(CORNER),
    };
    for mapper in [Mapper::Abc, Mapper::Own, Mapper::Sized(10_000)] {
        let ctx = &mut Context::new();
        pliron_circt::register_all(ctx);
        let library = library(ctx, &abc);
        let res = compile_sources(ctx, &[("gated.sv", source)], &config);
        assert!(!res.has_errors, "{}", res.render_diagnostics());
        lower(ctx, &res.modules, SMALL);
        let module = res.modules[0];
        let body = module.get_body(ctx);
        let (clock, enable) = (
            body.deref(ctx).get_argument(0),
            body.deref(ctx).get_argument(1),
        );
        let clock_type = clock.get_type(ctx);
        let gate = ClockGateOp::new(ctx, clock, enable, clock_type);
        gate.get_operation().insert_at_front(body, ctx);
        let gated = gate.result(ctx);
        for register in all::<CompRegOp>(ctx, &module) {
            Operation::replace_operand(register.get_operation(), ctx, 0, gated);
        }

        let counts = map_all(ctx, &module, &library, &abc, mapper);
        assert_eq!((counts.clock_gates, counts.flops), (1, 40));
        assert_eq!(counts.sizing.violations[1], 0);
        check_netlist(ctx, &module, &[library], NetlistForm::Mapped).expect("fully mapped");
        let used = histogram(ctx, &module);
        assert_eq!(used[&format!("{LIBRARY}__dlclkp_1")], 1);
        let netlist = write_verilog(ctx, &[module], &[], &[library]).expect("a netlist");
        check_verilog(&tools, "gated", &netlist, &used);
        let timing = Timing {
            clocks: vec![ClockPeriod {
                port: "clk".into(),
                period_ps: 10_000,
            }],
            io_delay_percent: 20,
        };
        // Only the port has a clock: tools take it through the gate on their own.
        let constraints = write_sdc(ctx, &module, &[library], &timing).expect("constraints");
        assert_eq!(constraints.matches("create_clock").count(), 1);

        // No buffer came between the gate and the flops.
        expand_cells(ctx, &module, &[library]).expect("expand the cells");
        let [gate] = all::<ClockGateOp>(ctx, &module)[..] else {
            panic!("one clock gate");
        };
        let registers = all::<CompRegOp>(ctx, &module);
        assert_eq!(registers.len(), 40);
        for register in registers {
            let clock = register.get_operation().deref(ctx).get_operand(0);
            assert_eq!(clock, gate.result(ctx));
        }
    }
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
        map_all(&mut ctx, &module, &library, &abc, Mapper::Abc);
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
