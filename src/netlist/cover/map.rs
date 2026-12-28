//! Mapping a module with a [`Cover`].

use std::collections::HashMap;

use pliron::{
    builtin::op_interfaces::SymbolOpInterface,
    context::{Context, Ptr},
    op::Op,
    operation::Operation,
    result::Result,
    value::Value,
    verify_error,
};

use super::{Cover, CoverEffort, CoverTiming, GateDelays};
use crate::{
    hw::ModuleOp,
    netlist::{
        ArcKind, ArcTables, CellDefOp, CellOp, GateSet, LibraryOp, LibraryTiming,
        cones::{Cones, Source},
        construct::{Nets, Part, build},
    },
    seq::{CompRegOp, FirRegOp},
    synth::{AigLit, bit_blast::is_routing},
};

/// Replace every `synth.and_inv` in `module` by cells of `library`, for the least area.
/// Returns the number of cells. It needs no other program.
///
/// It takes and leaves the module in the same forms as
/// [`map_with_abc`](crate::netlist::map_with_abc). `gates` must be the [`GateSet`] of
/// `library`, so the cells that the library marks as `dont_use` are not chosen. On an
/// error the module is not changed.
pub fn map_for_area(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    gates: &GateSet,
    effort: CoverEffort,
) -> Result<usize> {
    let cones = Cones::new(ctx, module)?;
    let cover = Cover::new(&cones.aig, gates, effort)
        .map_err(|e| verify_error!(module.loc(ctx), "cannot map: {}", e))?;
    replace(ctx, module, library, &cones, cover)
}

/// The delay at both ends of a path between registers, in ns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RegisterDelays {
    /// From the edge of the clock to the output.
    pub clock_to_output: f64,
    /// How long before the edge the input must have its value.
    pub setup: f64,
}

impl RegisterDelays {
    /// The largest delays of a flop, for a `slew` in ns at its inputs and a `load` in pF at
    /// its outputs. `None` if `cell` is not a flop with a delay and a setup time.
    pub fn of_cell(timing: &LibraryTiming, cell: &str, slew: f64, load: f64) -> Option<Self> {
        let mut clock_to_output: Option<f64> = None;
        let mut setup: Option<f64> = None;
        let later = |old: &mut Option<f64>, new: f64| {
            *old = Some(old.map_or(new, |old| old.max(new)));
        };
        let arcs = timing
            .cells
            .get(cell)?
            .pins
            .values()
            .flat_map(|pin| &pin.arcs);
        for arc in arcs {
            match (&arc.kind, &arc.tables) {
                (ArcKind::ClockToOutput(_), ArcTables::Delay { rise, fall }) => {
                    for table in [rise, fall].into_iter().flatten() {
                        later(&mut clock_to_output, table.delay.value(slew, load));
                    }
                }
                (ArcKind::Setup(_), ArcTables::Check { rise, fall }) => {
                    for table in [rise, fall].into_iter().flatten() {
                        later(&mut setup, table.value(slew, slew));
                    }
                }
                _ => {}
            }
        }
        Some(RegisterDelays {
            clock_to_output: clock_to_output?,
            setup: setup?,
        })
    }
}

/// What [`map_for_delay`] has to reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DelayGoal<'t> {
    pub delays: &'t GateDelays,
    pub registers: RegisterDelays,
    /// The time in ns that is enough. If it is `None`, or cannot be reached, the fastest
    /// cover sets it.
    pub target: Option<f64>,
}

/// Like [`map_for_area`], but for the least delay, or for a target. Where there is time
/// left, cells with a smaller area are taken. Returns the number of cells, and the delay of
/// the slowest path by the delays in `goal`.
///
/// A path starts at the output of a register or at a port, and ends at the input of a
/// register or at a port. [`DelayGoal::registers`] is what the registers add to it. A port adds
/// nothing. What instances of other modules add is not known, and is not counted.
pub fn map_for_delay(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    gates: &GateSet,
    effort: CoverEffort,
    goal: &DelayGoal<'_>,
) -> Result<(usize, f64)> {
    let cones = Cones::new(ctx, module)?;
    let arrival = |leaf: &Value| {
        let from_register = comes_from_register(ctx, library, *leaf);
        if from_register {
            goal.registers.clock_to_output
        } else {
            0.0
        }
    };
    let mut margins = vec![0.0; cones.aig.outputs.len()];
    for (root, source) in &cones.roots {
        if let Source::Output(index) = source
            && goes_to_register(ctx, library, *root)
            && let Some(margin) = margins.get_mut(*index)
        {
            *margin = goal.registers.setup;
        }
    }
    let timing = CoverTiming {
        delays: goal.delays,
        arrivals: cones.leaves.iter().map(arrival).collect(),
        margins,
        target: goal.target,
    };
    let cover = Cover::with_timing(&cones.aig, gates, effort, &timing)
        .map_err(|e| verify_error!(module.loc(ctx), "cannot map: {}", e))?;
    let delay = cover.delay.unwrap_or_default();
    let count = replace(ctx, module, library, &cones, cover)?;
    Ok((count, delay))
}

/// Whether `op` is a register, or a flop that is mapped already.
fn is_register(ctx: &Context, library: &LibraryOp, op: Ptr<Operation>) -> bool {
    let cell = Operation::get_op::<CellOp>(op, ctx).and_then(|cell| cell.cell(ctx).ok());
    let def = cell.and_then(|cell| library.cell(ctx, cell.cell.as_ref()));
    Operation::is_op::<CompRegOp>(op, ctx)
        || Operation::is_op::<FirRegOp>(op, ctx)
        || def.is_some_and(|def| def.flop(ctx).is_some())
}

/// Whether a bit is one of a register, looking through the routing of bits.
fn comes_from_register(ctx: &Context, library: &LibraryOp, bit: Value) -> bool {
    let mut waiting = vec![bit];
    while let Some(value) = waiting.pop() {
        let Some(op) = value.defining_op() else {
            continue;
        };
        if is_register(ctx, library, op) {
            return true;
        }
        if is_routing(ctx, op) {
            waiting.extend(op.deref(ctx).operands());
        }
    }
    false
}

/// Whether a register reads a bit, looking through the routing of bits.
fn goes_to_register(ctx: &Context, library: &LibraryOp, bit: Value) -> bool {
    let mut waiting = vec![bit];
    while let Some(value) = waiting.pop() {
        for user in value.uses(ctx).into_iter().map(|u| u.user_op()) {
            if is_register(ctx, library, user) {
                return true;
            }
            if is_routing(ctx, user) {
                waiting.extend(user.deref(ctx).results());
            }
        }
    }
    false
}

/// Put a cover into the module, in place of its nodes.
fn replace(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    cones: &Cones,
    cover: Cover<'_>,
) -> Result<usize> {
    let loc = module.loc(ctx);
    let cells = library.cells(ctx).into_iter();
    let cells: HashMap<String, CellDefOp> =
        cells.map(|c| (c.get_symbol_name(ctx).into(), c)).collect();
    let mut parts = vec![];
    let constants = [false, true].map(|value| Part::Constant {
        value,
        net: AigLit::constant(value),
    });
    // A tie that nothing reads would stay in the module.
    let used = |net: &AigLit| {
        let read = cover.cells.iter().any(|c| c.inputs.contains(net));
        read || cover.outputs.contains(net)
    };
    let constants = constants.into_iter().filter(|part| match part {
        Part::Constant { net, .. } => used(net),
        Part::Cell { .. } => true,
    });
    parts.extend(constants);
    for cell in &cover.cells {
        let gate = cell.gate;
        let Some(def) = cells.get(&gate.cell).copied() else {
            return Err(verify_error!(loc, "the library has no cell {}", gate.cell));
        };
        // Every input of the cell needs a driver. Those that make no difference for
        // this output are not among the inputs of the gate.
        let inputs = 0..def.inputs(ctx)?.len();
        let inputs = inputs.map(|pin| {
            let place = gate.inputs.iter().position(|i| *i == pin);
            place.and_then(|i| cell.inputs.get(i).copied())
        });
        let Some(inputs) = inputs.collect() else {
            return Err(verify_error!(
                loc,
                "an input of {} makes no difference",
                gate.cell
            ));
        };
        let outputs = 0..gate.outputs;
        let outputs = outputs.map(|pin| (pin == gate.output).then_some(cell.output));
        parts.push(Part::Cell {
            def,
            inputs,
            outputs: outputs.collect(),
        });
    }
    let leaves = 1..=cones.leaves.len();
    let leaves = leaves.filter_map(|var| AigLit::new(u32::try_from(var).ok()?));
    let nets = Nets {
        leaves: leaves.collect(),
        parts,
        outputs: cover.outputs,
    };
    build(ctx, module, library, cones, nets)
}
