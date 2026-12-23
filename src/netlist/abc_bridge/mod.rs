//! Mapping combinational logic to cells with ABC
//! (`docs/netlist_dialect.md`, "Mapping with ABC").
//!
//! ABC only chooses the cells and how they are connected. It sees no
//! registers, no names of the design and no clock.

mod blif;
mod cones;
mod process;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use pliron::{
    arg_err,
    builtin::op_interfaces::SymbolOpInterface,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::Op,
    operation::Operation,
    result::Result,
    value::Value,
    verify_error,
};

use super::{
    attributes::{CellClass, PinKind},
    cell::CellOp,
    library::{CellDefOp, LibraryOp},
    tie::TieOp,
};
use crate::{
    hw::{InstanceOp, ModuleOp},
    synth::{Aig, bit_blast::erase_unused_routing},
};
use blif::{Gate, read_gates};
use cones::{Cones, Source, cut, input_name, output_name};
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
    let cones = cut(ctx, module)?;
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
    build(ctx, module, library, &cones, parts)
}

/// A gate whose cell and pins are known to be right.
enum Part<'a> {
    Constant {
        value: bool,
        net: &'a str,
    },
    /// The nets are in the order of the pins. An output pin may be open.
    Cell {
        def: CellDefOp,
        inputs: Vec<&'a str>,
        outputs: Vec<Option<&'a str>>,
    },
}

/// Match the gates to the library, and check that every net has one driver,
/// which comes before the gates that read it.
fn resolve<'a>(
    ctx: &Context,
    library: &LibraryOp,
    cones: &Cones,
    gates: &[Gate<'a>],
    loc: &Location,
) -> Result<Vec<Part<'a>>> {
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
            (Part::Constant { value, net }, vec![*net])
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

/// Put the parts into `module`, in place of its nodes.
fn build(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    cones: &Cones,
    parts: Vec<Part<'_>>,
) -> Result<usize> {
    let body = module.get_body(ctx);
    let module_loc = module.loc(ctx);
    // A cell on an output is where the root was. What an inner cell came from
    // is not known, so it is where the module is.
    let mut locations: HashMap<String, Location> = HashMap::new();
    for (root, source) in &cones.roots {
        if let Source::Output(index) = source {
            let name = output_name(*index);
            locations.entry(name).or_insert_with(|| root.loc(ctx));
        }
    }
    let location = |nets: &[&str]| {
        let known = nets.iter().find_map(|net| locations.get(*net));
        known.unwrap_or(&module_loc).clone()
    };

    let first = cones.nodes.first().map(|n| n.get_operation());
    let insert = |ctx: &mut Context, op: Ptr<Operation>, loc: Location| {
        op.deref_mut(ctx).set_loc(loc);
        match first {
            Some(first) => op.insert_before(ctx, first),
            None => op.insert_at_front(body, ctx),
        }
    };
    let mut ties: HashMap<bool, Value> = HashMap::new();
    let mut tie = |ctx: &mut Context, value: bool, loc: Location| {
        *ties.entry(value).or_insert_with(|| {
            let tie = TieOp::new(ctx, value);
            insert(ctx, tie.get_operation(), loc);
            tie.result(ctx)
        })
    };

    let mut nets: HashMap<String, Value> = HashMap::new();
    for (index, leaf) in cones.leaves.iter().enumerate() {
        nets.insert(input_name(index), *leaf);
    }
    let mut names = InstanceNames::new(ctx, module);
    let mut count = 0usize;
    for part in parts {
        match part {
            Part::Constant { value, net } => {
                let loc = location(&[net]);
                nets.insert(net.to_string(), tie(ctx, value, loc));
            }
            Part::Cell {
                def,
                inputs,
                outputs,
            } => {
                // `resolve` has seen that each of them has a driver.
                let inputs = inputs.iter().filter_map(|net| nets.get(*net).copied());
                let inputs = inputs.collect();
                let cell = CellOp::new(ctx, library, &def, &names.next(), inputs)?;
                let driven: Vec<&str> = outputs.iter().flatten().copied().collect();
                insert(ctx, cell.get_operation(), location(&driven));
                for (net, value) in outputs.iter().zip(cell.results(ctx)) {
                    if let Some(net) = net {
                        nets.insert((*net).to_string(), value);
                    }
                }
                count = count.saturating_add(1);
            }
        }
    }

    for (root, source) in &cones.roots {
        let new = match source {
            Source::Constant(value) => tie(ctx, *value, root.loc(ctx)),
            Source::Net(net) => *net,
            Source::Output(index) => match nets.get(&output_name(*index)) {
                Some(net) => *net,
                None => return arg_err!(module_loc, "nothing drives {}", output_name(*index)),
            },
        };
        root.replace_all_uses_with(ctx, &new);
    }
    // Users first, so that no node is erased while another one reads it.
    for node in cones.nodes.iter().rev() {
        Operation::erase(node.get_operation(), ctx);
    }
    erase_unused_routing(ctx, body);
    Ok(count)
}

/// Names for new instances: `u0`, `u1` and so on, without those that the module
/// has already.
struct InstanceNames {
    taken: HashSet<String>,
    next: usize,
}

impl InstanceNames {
    fn new(ctx: &Context, module: &ModuleOp) -> Self {
        // A strict AIG has no other ops with an instance name.
        let body = module.get_body(ctx);
        let taken = body.deref(ctx).iter(ctx).filter_map(|op| {
            let instance = Operation::get_op::<InstanceOp>(op, ctx)?;
            instance.instance_name(ctx).ok().map(String::from)
        });
        InstanceNames {
            taken: taken.collect(),
            next: 0,
        }
    }

    fn next(&mut self) -> String {
        loop {
            let name = format!("u{}", self.next);
            self.next = self.next.saturating_add(1);
            if !self.taken.contains(&name) {
                return name;
            }
        }
    }
}
