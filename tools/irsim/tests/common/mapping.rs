//! Mapping a module to the cells of `sky130_fd_sc_hd`.

use super::tools::{Tools, liberty_files};
use super::{SMALL, config, lower, sources};
use pliron::{context::Context, linked_list::ContainsLinkedList, op::Op, operation::Operation};
use pliron_circt::{
    hw::ModuleOp,
    netlist::{
        Abc, ClockPeriod, CoverEffort, DelayGoal, GateDelays, GateSet, LibraryOp, RegisterDelays,
        Timing, buffer_fanout, map_for_area, map_for_delay, map_registers, map_ties, map_with_abc,
        read_liberty, read_timing, write_sdc,
    },
    synth::{lower_sync_resets, lower_to_strict_aig},
};
use std::path::Path;
use v_parser::driver::compile_sources;

pub const LIBRARY: &str = "sky130_fd_sc_hd";
pub const CORNER: &str = "sky130_fd_sc_hd__tt_025C_1v80.lib";
pub const DONT_USE: &str = include_str!("../../../../flow/sky130_fd_sc_hd.dont_use");

/// The library, with the cells marked that the flow must not use.
pub fn library(ctx: &mut Context, abc: &Abc) -> LibraryOp {
    let text = std::fs::read_to_string(&abc.liberty).expect("the Liberty file");
    let name = LIBRARY.try_into().expect("a name");
    let library = read_liberty(ctx, name, &text).expect("a library").library;
    for name in DONT_USE.lines().filter(|l| !l.starts_with('#')) {
        library.mark_dont_use(ctx, name).expect("a cell");
    }
    library
}

pub fn all<T: Op>(ctx: &Context, module: &ModuleOp) -> Vec<T> {
    let body = module.get_body(ctx).deref(ctx);
    let ops = body.iter(ctx);
    ops.filter_map(|op| Operation::get_op::<T>(op, ctx))
        .collect()
}

/// How many cells each step makes.
#[derive(Debug)]
pub struct Counts {
    pub logic: usize,
    pub flops: usize,
    pub ties: usize,
    pub buffers: usize,
}

pub const MAX_FANOUT: usize = 16;

fn to_strict_aig(ctx: &mut Context, module: &ModuleOp) {
    let body = module.get_body(ctx);
    lower_sync_resets(ctx, body).expect("synchronous resets");
    lower_to_strict_aig(ctx, body).expect("strict AIG");
}

/// Who chooses the cells of the logic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapper {
    Abc,
    /// `map_for_area`
    Own,
    /// `map_for_delay`
    OwnDelay,
}

/// The slew in ns and the load in pF for which our mapper takes the delays.
pub const NOMINAL: (f64, f64) = (0.2, 0.004);

/// The delays of `gates` at [`NOMINAL`], and those of a flop.
pub fn delays(
    ctx: &Context,
    library: &LibraryOp,
    gates: &GateSet,
    liberty: &Path,
) -> (GateDelays, RegisterDelays) {
    let text = std::fs::read_to_string(liberty).expect("the Liberty file");
    let timing = read_timing(&text).expect("the delays");
    let (slew, load) = NOMINAL;
    let delays = GateDelays::new(ctx, library, gates, &timing, slew, load);
    let flop = RegisterDelays::of_cell(&timing, &format!("{LIBRARY}__dfxtp_1"), slew, load);
    (
        delays.expect("the delays of all gates"),
        flop.expect("a flop"),
    )
}

/// Take a module in synth form to a fully mapped netlist.
pub fn map_all(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    abc: &Abc,
    mapper: Mapper,
) -> Counts {
    to_strict_aig(ctx, module);
    let logic = match mapper {
        Mapper::Abc => map_with_abc(ctx, module, library, abc),
        Mapper::Own => {
            let gates = GateSet::new(ctx, library);
            map_for_area(ctx, module, library, &gates, CoverEffort::default())
        }
        Mapper::OwnDelay => {
            let gates = GateSet::new(ctx, library);
            let (delays, registers) = delays(ctx, library, &gates, &abc.liberty);
            let goal = DelayGoal {
                delays: &delays,
                registers,
                target: None,
            };
            let effort = CoverEffort::default();
            let found = map_for_delay(ctx, module, library, &gates, effort, &goal);
            found.map(|(cells, _)| cells)
        }
    };
    let logic = logic.expect("map the logic");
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

/// Import `design` in synth form.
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

/// Import `design` as the strict AIG that is mapped.
pub fn strict_aig(ctx: &mut Context, design: &str) -> ModuleOp {
    let module = import(ctx, design);
    to_strict_aig(ctx, &module);
    module
}

/// Import `design` and take it to a fully mapped netlist.
pub fn mapped(
    ctx: &mut Context,
    tools: &Tools,
    design: &str,
    mapper: Mapper,
) -> (ModuleOp, LibraryOp) {
    let abc = Abc {
        program: tools.abc.clone().into(),
        liberty: liberty_files().expect("the library").join(CORNER),
    };
    let library = library(ctx, &abc);
    let module = import(ctx, design);
    map_all(ctx, &module, &library, &abc, mapper);
    (module, library)
}

/// The timing constraints of `design`, with the period of its `config.toml`.
pub fn constraints(ctx: &Context, module: &ModuleOp, library: &LibraryOp, design: &str) -> String {
    let config = config(design);
    let timing = Timing {
        clocks: vec![ClockPeriod {
            port: config.clock.expect("clock in config.toml"),
            period_ps: config.clock_period_ps.expect("clock_period_ns"),
        }],
        io_delay_percent: 20,
    };
    write_sdc(ctx, module, &[*library], &timing).expect("constraints")
}
