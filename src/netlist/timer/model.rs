//! The timing of a cell with its pins as numbers, so that nothing is looked up by name.

use pliron::{builtin::op_interfaces::SymbolOpInterface, identifier::Identifier, op::Op};
use pliron::{context::Context, result::Result, verify_error};

use super::Edges;
use crate::netlist::library::area;
use crate::netlist::{
    ArcKind, ArcTables, CellDefOp, Delay, LibraryTiming, PinTiming, Sense, Table,
};

/// How an input changes an output.
#[derive(Clone, Debug)]
pub(super) struct Arc<'t> {
    /// The number of the input.
    pub from: usize,
    pub sense: Option<Sense>,
    /// For a rising and for a falling output.
    pub tables: [Option<&'t Delay>; 2],
}

#[derive(Clone, Debug)]
pub(super) struct Output<'t> {
    /// From inputs that are not a clock.
    pub arcs: Vec<Arc<'t>>,
    /// From the clock.
    pub clocked: Vec<Arc<'t>>,
    pub max_capacitance: f64,
    pub max_transition: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Input<'t> {
    pub capacitance: Edges,
    pub max_transition: f64,
    /// The setup time, for a rising and for a falling input, by the slew of the clock and
    /// of the input.
    pub setup: Vec<[Option<&'t Table>; 2]>,
}

/// The timing of one cell of the library.
#[derive(Clone, Debug)]
pub(super) struct Model<'t> {
    pub cell: Identifier,
    pub area: f64,
    pub inputs: Vec<Input<'t>>,
    pub outputs: Vec<Output<'t>>,
}

impl<'t> Model<'t> {
    /// Fails if the file has nothing about a pin.
    pub fn new(ctx: &Context, def: &CellDefOp, timing: &'t LibraryTiming) -> Result<Self> {
        let cell = def.get_symbol_name(ctx).to_string();
        let missing = |pin: &str| {
            let loc = def.loc(ctx);
            verify_error!(loc, "there is no timing for pin {} of {}", pin, cell)
        };
        let names = |pins: Vec<crate::netlist::Pin>| -> Vec<String> {
            pins.into_iter().map(|p| String::from(p.name)).collect()
        };
        let inputs = names(def.inputs(ctx)?);
        let outputs = names(def.outputs(ctx)?);
        let of = |pin: &String| -> Result<&'t PinTiming> {
            let pins = timing.cells.get(&cell).map(|c| &c.pins);
            pins.and_then(|pins| pins.get(pin))
                .ok_or_else(|| missing(pin))
        };
        let limit = |limit: Option<f64>| limit.unwrap_or(f64::INFINITY);
        let to_input = |name: &String| {
            let pin = of(name)?;
            let mut setup = vec![];
            for arc in &pin.arcs {
                if let (ArcKind::Setup(_), ArcTables::Check { rise, fall }) =
                    (&arc.kind, &arc.tables)
                {
                    setup.push([rise.as_ref(), fall.as_ref()]);
                }
            }
            Ok(Input {
                capacitance: [pin.rise_capacitance, pin.fall_capacitance],
                max_transition: limit(pin.max_transition),
                setup,
            })
        };
        let to_output = |name: &String| {
            let pin = of(name)?;
            let (mut arcs, mut clocked) = (vec![], vec![]);
            for arc in &pin.arcs {
                let ArcTables::Delay { rise, fall } = &arc.tables else {
                    continue;
                };
                let from = inputs.iter().position(|i| *i == arc.from);
                let list = match arc.kind {
                    ArcKind::Combinational => &mut arcs,
                    ArcKind::ClockToOutput(_) => &mut clocked,
                    // An asynchronous reset is not timed, see `write_sdc`.
                    _ => continue,
                };
                list.push(Arc {
                    from: from.ok_or_else(|| missing(&arc.from))?,
                    sense: arc.sense,
                    tables: [rise.as_ref(), fall.as_ref()],
                });
            }
            Ok(Output {
                arcs,
                clocked,
                max_capacitance: limit(pin.max_capacitance),
                max_transition: limit(pin.max_transition),
            })
        };
        Ok(Model {
            cell: def.get_symbol_name(ctx),
            area: area(ctx, def),
            inputs: inputs.iter().map(to_input).collect::<Result<_>>()?,
            outputs: outputs.iter().map(to_output).collect::<Result<_>>()?,
        })
    }
}
