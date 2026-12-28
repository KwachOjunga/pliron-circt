//! Technology-mapped netlist dialect (`netlist`) for [pliron].
//!
//! Instances of the cells of a library, connected by single-bit nets: what is
//! built, and from which parts. What a cell computes is in its definition.
//! See `docs/netlist_dialect.md`.

pub(crate) mod abc_bridge;
pub(crate) mod attributes;
pub(crate) mod cell;
pub(crate) mod check;
pub(crate) mod clock_gates;
pub(crate) mod cones;
pub(crate) mod constants;
pub(crate) mod construct;
pub(crate) mod cover;
pub(crate) mod enables;
pub(crate) mod expand;
pub(crate) mod fanout;
pub(crate) mod flops;
pub(crate) mod gate_set;
pub(crate) mod liberty;
pub(crate) mod library;
pub(crate) mod matching;
pub(crate) mod names;
pub(crate) mod nets;
pub(crate) mod registers;
pub(crate) mod sdc;
pub(crate) mod tie;
pub(crate) mod timer;
pub(crate) mod verilog;
pub(crate) mod verilog_names;

#[cfg(test)]
mod expand_tests;
#[cfg(test)]
mod finish_tests;
#[cfg(test)]
mod gate_set_tests;
#[cfg(test)]
mod matching_tests;
#[cfg(test)]
mod register_tests;
#[cfg(test)]
mod sdc_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod verilog_tests;

pub use abc_bridge::{Abc, map_with_abc};
pub use attributes::*;
pub use cell::CellOp;
pub use check::{NetlistForm, check_netlist, is_fully_mapped};
pub use clock_gates::map_clock_gates;
pub use cones::{Cones, Source};
pub use constants::map_ties;
pub use cover::{
    Cover, CoverCell, CoverEffort, CoverError, CoverTiming, DelayGoal, GateDelays, RegisterDelays,
    map_for_area, map_for_delay,
};
pub use enables::map_enables;
pub use expand::expand_cells;
pub use fanout::buffer_fanout;
pub use gate_set::{GateSet, LibraryGate, Match, Skipped};
pub use liberty::{
    ArcKind, ArcTables, BlackBox, CellTiming, Delay, Edge, Liberty, LibertyError, LibraryTiming,
    PinTiming, Sense, Table, TimingArc, read_liberty, read_timing,
};
pub use library::{CellDefOp, LibraryOp, YieldOp};
pub use matching::{CutGates, CutMatch};
pub use registers::{RegisterOptions, map_registers, map_registers_with};
pub use sdc::{ClockPeriod, Timing, write_sdc};
pub use tie::TieOp;
pub use timer::{Sizing, Timer, TimerOptions, Violation, size_cells};
pub use verilog::write_verilog;

use pliron::{context::Context, op::Op};

/// Register the `netlist` dialect and its ops in [Context].
pub fn register(ctx: &mut Context) {
    LibraryOp::register(ctx);
    CellDefOp::register(ctx);
    YieldOp::register(ctx);
    CellOp::register(ctx);
    TieOp::register(ctx);
}
