//! Mapping a module to the cells of `sky130_fd_sc_hd`.

use super::tools::{Tools, liberty_files};
use super::{SMALL, config, lower, sources};
use pliron::{context::Context, linked_list::ContainsLinkedList, op::Op, operation::Operation};
use pliron_circt::{
    hw::ModuleOp,
    netlist::{
        Abc, CellDefOp, CellOp, ClockPeriod, CoverEffort, DelayGoal, GateDelays, GateSet,
        LibraryOp, LibraryTiming, RegisterDelays, RegisterOptions, Sizing, TimerOptions, Timing,
        buffer_fanout, map_clock_gates, map_enables, map_for_area, map_for_delay, map_registers,
        map_ties, map_with_abc, read_liberty, read_timing, size_cells, write_sdc,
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
    /// Those of `flops` that have an enable.
    pub enables: usize,
    pub clock_gates: usize,
    pub ties: usize,
    pub buffers: usize,
    pub sizing: Sizing,
}

/// The part of the period that is outside, at the inputs and at the outputs.
const IO_DELAY_PERCENT: u8 = 20;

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
    /// `map_for_delay`, and at the end `size_cells` for a clock with this period in ps.
    Sized(u64),
}

/// The slew in ns and the load in pF for which our mapper takes the delays.
pub const NOMINAL: (f64, f64) = (0.2, 0.004);

/// The delays of the library in a Liberty file.
pub fn timing(liberty: &Path) -> LibraryTiming {
    let text = std::fs::read_to_string(liberty).expect("the Liberty file");
    read_timing(&text).expect("the delays")
}

/// What `constraints` says, for a clock with this period.
pub fn timer_options(period_ps: u64) -> TimerOptions {
    let period = period_ps as f64 / 1000.0;
    let io_delay = period * f64::from(IO_DELAY_PERCENT) / 100.0;
    TimerOptions {
        period,
        clock_slew: 0.0,
        input_delay: io_delay,
        input_slew: 0.0,
        output_delay: io_delay,
        output_load: 0.0,
        wire_load: 0.0,
    }
}

/// The delays of `gates` at [`NOMINAL`], and those of a flop.
pub fn delays(
    ctx: &Context,
    library: &LibraryOp,
    gates: &GateSet,
    liberty: &Path,
) -> (GateDelays, RegisterDelays) {
    let timing = timing(liberty);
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
    // ABC makes the netlist as before, so that there is one to compare with.
    let enables = match mapper {
        Mapper::Abc => 0,
        _ => {
            let gates = GateSet::new(ctx, library);
            let options = RegisterOptions::default();
            let enables = map_enables(ctx, module, library, &gates, options);
            enables.expect("map the enables")
        }
    };
    let logic = match mapper {
        Mapper::Abc => map_with_abc(ctx, module, library, abc),
        Mapper::Own => {
            let gates = GateSet::new(ctx, library);
            map_for_area(ctx, module, library, &gates, CoverEffort::default())
        }
        Mapper::OwnDelay | Mapper::Sized(_) => {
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
    let clock_gates = map_clock_gates(ctx, module, library).expect("map the clock gates");
    map_registers(ctx, module, library).expect("map the registers");
    // Those of `map_enables` too, which makes flops of whole registers.
    let flops = all::<CellOp>(ctx, module)
        .into_iter()
        .filter(|cell| definition(ctx, library, cell).flop(ctx).is_some())
        .count();
    let ties = map_ties(ctx, module, library).expect("map the constants");
    let buffer = format!("{LIBRARY}__buf_4");
    let buffers = buffer_fanout(ctx, module, library, &buffer, MAX_FANOUT).expect("buffer");
    let sizing = match mapper {
        Mapper::Sized(period_ps) => {
            let timing = timing(&abc.liberty);
            let options = timer_options(period_ps);
            let sizing = size_cells(ctx, module, library, &timing, options, &buffer);
            let sizing = sizing.expect("size the cells");
            println!("{sizing:?}");
            sizing
        }
        _ => Sizing::default(),
    };
    Counts {
        logic,
        flops,
        enables,
        clock_gates,
        ties,
        buffers: buffers + sizing.buffers,
        sizing,
    }
}

/// The definition of a cell in a module.
pub fn definition(ctx: &Context, library: &LibraryOp, cell: &CellOp) -> CellDefOp {
    let name: String = cell.cell(ctx).expect("a cell").cell.into();
    library.cell(ctx, &name).expect("a cell of the library")
}

/// The area of all cells of a module, in µm².
pub fn area(ctx: &Context, module: &ModuleOp, library: &LibraryOp) -> f64 {
    let area = |cell: CellOp| {
        let area = definition(ctx, library, &cell).get_attr_area(ctx);
        area.map_or(0.0, |a| f64::from(a.clone()))
    };
    all::<CellOp>(ctx, module).into_iter().map(area).sum()
}

/// The mapper with sizes, for the clock of `design`.
pub fn sized(design: &str) -> Mapper {
    let period = config(design).clock_period_ps;
    Mapper::Sized(period.expect("clock_period_ns in config.toml"))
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
        io_delay_percent: IO_DELAY_PERCENT,
    };
    write_sdc(ctx, module, &[*library], &timing).expect("constraints")
}
