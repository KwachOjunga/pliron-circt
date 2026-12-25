//! Delays that do not depend on the load, for choosing cells before there is one.

use std::collections::HashMap;

use pliron::{builtin::op_interfaces::SymbolOpInterface, context::Context};

use super::CoverError;
use crate::netlist::{
    ArcTables, CellDefOp, Delay, GateSet, LibraryGate, LibraryOp, LibraryTiming, Sense,
};

/// A time in ns for a rising and for a falling edge.
pub(super) type Edges = [f64; 2];

pub(super) const NEVER: Edges = [f64::NEG_INFINITY; 2];
pub(super) const ALWAYS: Edges = [f64::INFINITY; 2];

pub(super) fn latest(edges: Edges) -> f64 {
    let [rise, fall] = edges;
    rise.max(fall)
}

/// The delay from an input to the output, by the edge at the input and then by the one
/// at the output. An edge that cannot cause the other one has minus infinity.
pub(super) type PinDelay = [Edges; 2];

/// The latest edges at the output, if the input has these.
pub(super) fn through(delay: &PinDelay, input: Edges) -> Edges {
    let [by_rise, by_fall] = delay;
    let [rise, fall] = input;
    let latest = |a: f64, b: f64| (rise + a).max(fall + b);
    [
        latest(by_rise[0], by_fall[0]),
        latest(by_rise[1], by_fall[1]),
    ]
}

/// When the input must be there at the latest, if the output must be at these times.
pub(super) fn back(delay: &PinDelay, output: Edges) -> Edges {
    let [rise, fall] = output;
    delay.map(|[to_rise, to_fall]| (rise - to_rise).min(fall - to_fall))
}

/// The delay of every gate of a [`GateSet`], for one slew at the inputs and one load at
/// the output.
///
/// The real load of a cell is only known when all others are chosen. So this is good
/// for choosing cells, and not for saying whether a design is fast enough.
#[derive(Clone, Debug, PartialEq)]
pub struct GateDelays {
    /// By the cell and the number of the output, for each of [`LibraryGate::inputs`].
    pub(super) gates: HashMap<(String, usize), Vec<PinDelay>>,
}

impl GateDelays {
    /// Take the delays for a `slew` in ns and a `load` in pF. `timing` must be of the same
    /// library.
    pub fn new(
        ctx: &Context,
        library: &LibraryOp,
        gates: &GateSet,
        timing: &LibraryTiming,
        slew: f64,
        load: f64,
    ) -> Result<Self, CoverError> {
        let cells = library.cells(ctx).into_iter();
        let cells: HashMap<String, CellDefOp> =
            cells.map(|c| (c.get_symbol_name(ctx).into(), c)).collect();
        let mut found = HashMap::new();
        for gate in gates.gates() {
            let def = cells.get(&gate.cell);
            let pins = def.and_then(|def| delays(ctx, def, gate, timing, slew, load));
            let pins = pins.ok_or_else(|| CoverError::NoTiming(gate.cell.clone()))?;
            found.insert((gate.cell.clone(), gate.output), pins);
        }
        Ok(GateDelays { gates: found })
    }

    /// The delay in ns from an input of a gate, by its place in [`LibraryGate::inputs`],
    /// to the output. The first index is the edge at the input, the second the one at the
    /// output: 0 is rising. Minus infinity if one cannot cause the other.
    pub fn delay(&self, gate: &LibraryGate, input: usize) -> Option<[[f64; 2]; 2]> {
        self.of(gate).get(input).copied()
    }

    pub(super) fn of(&self, gate: &LibraryGate) -> &[PinDelay] {
        let key = (gate.cell.clone(), gate.output);
        self.gates.get(&key).map_or(&[], Vec::as_slice)
    }
}

/// `None` if an input has no arc.
fn delays(
    ctx: &Context,
    def: &CellDefOp,
    gate: &LibraryGate,
    timing: &LibraryTiming,
    slew: f64,
    load: f64,
) -> Option<Vec<PinDelay>> {
    let (inputs, outputs) = (def.inputs(ctx).ok()?, def.outputs(ctx).ok()?);
    let output = String::from(outputs.get(gate.output)?.name.clone());
    let arcs = &timing.cells.get(&gate.cell)?.pins.get(&output)?.arcs;
    let of_pin = |pin: &usize| {
        let name = String::from(inputs.get(*pin)?.name.clone());
        let mut delay = [NEVER; 2];
        for arc in arcs.iter().filter(|arc| arc.from == name) {
            let ArcTables::Delay { rise, fall } = &arc.tables else {
                continue;
            };
            let at = |table: &Option<Delay>| table.as_ref().map(|t| t.delay.value(slew, load));
            let [by_rise, by_fall] = &mut delay;
            let [rise, fall] = [at(rise), at(fall)].map(|d| d.unwrap_or(f64::NEG_INFINITY));
            if arc.sense != Some(Sense::Negative) {
                by_rise[0] = by_rise[0].max(rise);
                by_fall[1] = by_fall[1].max(fall);
            }
            if arc.sense != Some(Sense::Positive) {
                by_fall[0] = by_fall[0].max(rise);
                by_rise[1] = by_rise[1].max(fall);
            }
        }
        let known = delay.iter().any(|d| latest(*d).is_finite());
        known.then_some(delay)
    };
    gate.inputs.iter().map(of_pin).collect()
}

/// What a cover for delay has to reach.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverTiming<'t> {
    pub delays: &'t GateDelays,
    /// When each input of the graph has its value, in ns. For an input that is not in the
    /// list, at 0. For the output of a register it is the delay from its clock.
    pub arrivals: Vec<f64>,
    /// The time that is needed after each output of the graph, in ns. For the next value
    /// of a register it is the setup time.
    pub margins: Vec<f64>,
    /// The time that is enough, in ns. The cover then has the least area that the mapper
    /// finds for it. If it is `None`, or cannot be reached, the fastest cover sets it.
    pub target: Option<f64>,
}

impl<'t> CoverTiming<'t> {
    /// Be as fast as possible, from inputs that all have their value at 0.
    pub fn fastest(delays: &'t GateDelays) -> Self {
        CoverTiming {
            delays,
            arrivals: vec![],
            margins: vec![],
            target: None,
        }
    }
}
