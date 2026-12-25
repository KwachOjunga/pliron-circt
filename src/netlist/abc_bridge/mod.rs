//! Mapping combinational logic to cells with ABC
//! (`docs/netlist_dialect.md`, "Mapping with ABC").
//!
//! ABC only chooses the cells and how they are connected. It sees no
//! registers, no names of the design and no clock.

mod blif;
mod process;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use pliron::{
    arg_err, builtin::op_interfaces::SymbolOpInterface, context::Context, location::Location,
    op::Op, result::Result, verify_error,
};

use super::{
    attributes::{CellClass, PinKind},
    cones::{Cones, input_name, output_name},
    construct::{Nets, Part, build},
    library::{CellDefOp, LibraryOp},
};
use crate::{hw::ModuleOp, synth::Aig};
use blif::{Gate, read_gates};
pub use process::Abc;

/// The cells that ABC uses for constants. No library has them.
const CONSTANTS: [(&str, bool); 2] = [("_const0_", false), ("_const1_", true)];

/// Replace every `synth.and_inv` in `module` by cells of `library` that `abc`
/// chooses. Returns the number of cells.
///
/// The module must be in [`Form::StrictAig`](crate::synth::Form::StrictAig),
/// and is then in [`NetlistForm::Partial`](super::NetlistForm::Partial).
/// Ports, registers and instances stay as they are, and so does the bit routing
/// next to them. An output that turns out to be constant becomes a
/// `netlist.tie` without a cell.
///
/// Cells that the library marks as `dont_use` are not chosen. Only cells of
/// class `combinational` and `buffer` are, because the others hold state, or do
/// something that is not known here.
///
/// Drive strengths are not chosen for the load that a cell has. On an error the
/// module is not changed.
pub fn map_with_abc(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    abc: &Abc,
) -> Result<usize> {
    let loc = module.loc(ctx);
    let excluded = library
        .cells(ctx)
        .into_iter()
        .filter(|c| c.is_dont_use(ctx));
    let excluded: Vec<String> = excluded.map(|c| c.get_symbol_name(ctx).into()).collect();
    map_with(ctx, module, library, |graph| {
        let bytes = graph
            .write()
            .map_err(|e| verify_error!(loc.clone(), "AIGER: {}", e))?;
        abc.map(&bytes, &excluded)
            .map_err(|e| verify_error!(loc.clone(), "{}", e))
    })
}

/// [`map_with_abc`], where `map` makes a BLIF file from the graph.
fn map_with(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    map: impl FnOnce(&Aig) -> Result<String>,
) -> Result<usize> {
    let loc = module.loc(ctx);
    let cones = Cones::new(ctx, module)?;
    // ABC does not write a proper file for a graph without outputs.
    let text = if cones.aig.outputs.is_empty() {
        String::from(".end")
    } else {
        map(&cones.aig)?
    };
    let gates = match read_gates(&text) {
        Ok(gates) => gates,
        Err(e) => return arg_err!(loc, "the BLIF file from ABC: {}", e),
    };
    let parts = resolve(ctx, library, &cones, &gates, &loc)?;
    let leaves: Vec<String> = (0..cones.leaves.len()).map(input_name).collect();
    let outputs = 0..cones.aig.outputs.len();
    let outputs: Vec<String> = outputs.map(output_name).collect();
    let nets = Nets {
        leaves: leaves.iter().map(String::as_str).collect(),
        parts,
        outputs: outputs.iter().map(String::as_str).collect(),
    };
    build(ctx, module, library, &cones, nets)
}

/// Match the gates to the library, and check that every net has one driver,
/// which comes before the gates that read it.
fn resolve<'a>(
    ctx: &Context,
    library: &LibraryOp,
    cones: &Cones,
    gates: &[Gate<'a>],
    loc: &Location,
) -> Result<Vec<Part<&'a str>>> {
    let cells = library.cells(ctx).into_iter();
    let cells: HashMap<String, CellDefOp> =
        cells.map(|c| (c.get_symbol_name(ctx).into(), c)).collect();
    let mut driven: HashSet<String> = (0..cones.leaves.len()).map(input_name).collect();
    let mut parts = Vec::new();
    for gate in gates {
        let cell = gate.cell;
        let constant = CONSTANTS.iter().find(|(name, _)| *name == cell);
        let (part, outputs) = if let Some((_, value)) = constant {
            let [(_, net)] = gate.pins.as_slice() else {
                return arg_err!(loc.clone(), "ABC used {} with a wrong pin", cell);
            };
            let value = *value;
            (Part::Constant { value, net: *net }, vec![*net])
        } else {
            let Some(def) = cells.get(cell).copied() else {
                return arg_err!(
                    loc.clone(),
                    "ABC used cell {}, which library @{} does not have",
                    cell,
                    library.get_symbol_name(ctx)
                );
            };
            let class = def.class(ctx)?;
            if !matches!(class, CellClass::Combinational | CellClass::Buffer) {
                return arg_err!(
                    loc.clone(),
                    "ABC used cell {}, whose class is not combinational or buffer",
                    cell
                );
            }
            if def.is_dont_use(ctx) {
                return arg_err!(
                    loc.clone(),
                    "ABC used cell {}, which the library says not to use",
                    cell
                );
            }
            let mut pins: HashMap<&str, &'a str> = HashMap::new();
            for (pin, net) in &gate.pins {
                if pins.insert(pin, net).is_some() {
                    return arg_err!(loc.clone(), "pin {} of a {} has two nets", pin, cell);
                }
            }
            let mut inputs = Vec::new();
            for pin in def.inputs(ctx)? {
                let Some(net) = pins.remove(pin.name.as_ref()) else {
                    return arg_err!(
                        loc.clone(),
                        "input {} of a {} has no net",
                        pin.name.as_ref(),
                        cell
                    );
                };
                if pin.kind != PinKind::Data {
                    return arg_err!(
                        loc.clone(),
                        "input {} of {} is not for data",
                        pin.name.as_ref(),
                        cell
                    );
                }
                if !driven.contains(net) {
                    return arg_err!(
                        loc.clone(),
                        "a {} reads net {} before anything drives it",
                        cell,
                        net
                    );
                }
                inputs.push(net);
            }
            let outputs = def.outputs(ctx)?.into_iter();
            let outputs: Vec<Option<&str>> =
                outputs.map(|pin| pins.remove(pin.name.as_ref())).collect();
            if let Some(pin) = pins.keys().next() {
                return arg_err!(loc.clone(), "cell {} has no pin {}", cell, pin);
            }
            let nets = outputs.iter().flatten().copied().collect();
            let part = Part::Cell {
                def,
                inputs,
                outputs,
            };
            (part, nets)
        };
        for net in outputs {
            if !driven.insert(net.to_string()) {
                return arg_err!(loc.clone(), "net {} has two drivers", net);
            }
        }
        parts.push(part);
    }
    for index in 0..cones.aig.outputs.len() {
        if !driven.contains(&output_name(index)) {
            return arg_err!(loc.clone(), "nothing drives output {}", output_name(index));
        }
    }
    Ok(parts)
}
