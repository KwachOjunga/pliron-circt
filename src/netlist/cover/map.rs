//! Mapping a module with a [`Cover`].

use std::collections::HashMap;

use pliron::{
    builtin::op_interfaces::SymbolOpInterface, context::Context, op::Op, result::Result,
    verify_error,
};

use super::{Cover, CoverEffort};
use crate::{
    hw::ModuleOp,
    netlist::{
        CellDefOp, GateSet, LibraryOp,
        cones::Cones,
        construct::{Nets, Part, build},
    },
    synth::AigLit,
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
    let loc = module.loc(ctx);
    let cones = Cones::new(ctx, module)?;
    let cover = Cover::new(&cones.aig, gates, effort)
        .map_err(|e| verify_error!(loc.clone(), "cannot map: {}", e))?;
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
    build(ctx, module, library, &cones, nets)
}
