//! Putting the cells that a mapper chose into a module.

use std::{collections::HashMap, fmt::Debug, hash::Hash};

use pliron::{
    arg_err,
    context::{Context, Ptr},
    location::{Located, Location},
    op::Op,
    operation::Operation,
    result::Result,
    value::Value,
};

use super::{
    cell::CellOp,
    cones::{Cones, Source},
    library::{CellDefOp, LibraryOp},
    names::InstanceNames,
    tie::TieOp,
};
use crate::{hw::ModuleOp, synth::bit_blast::erase_unused_routing};

/// A gate whose cell and pins are known to be right.
pub(super) enum Part<K> {
    Constant {
        value: bool,
        net: K,
    },
    /// The nets are in the order of the pins. An output pin may be open.
    Cell {
        def: CellDefOp,
        inputs: Vec<K>,
        outputs: Vec<Option<K>>,
    },
}

/// What a mapper made of [`Cones`]. `K` is the name of a net.
pub(super) struct Nets<K> {
    /// The net of each leaf.
    pub leaves: Vec<K>,
    /// Each comes after those that drive its inputs.
    pub parts: Vec<Part<K>>,
    /// The net of each output of the graph.
    pub outputs: Vec<K>,
}

/// Put the parts into `module`, in place of its nodes. Returns the number of cells.
pub(super) fn build<K: Copy + Eq + Hash + Debug>(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    cones: &Cones,
    nets: Nets<K>,
) -> Result<usize> {
    let body = module.get_body(ctx);
    let module_loc = module.loc(ctx);
    // A cell on an output is where the root was. What an inner cell came from
    // is not known, so it is where the module is.
    let mut locations: HashMap<K, Location> = HashMap::new();
    for (root, source) in &cones.roots {
        if let Source::Output(index) = source {
            if let Some(net) = nets.outputs.get(*index) {
                locations.entry(*net).or_insert_with(|| root.loc(ctx));
            }
        }
    }
    let location = |nets: &[K]| {
        let known = nets.iter().find_map(|net| locations.get(net));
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

    let leaves = nets
        .leaves
        .iter()
        .copied()
        .zip(cones.leaves.iter().copied());
    let mut values: HashMap<K, Value> = leaves.collect();
    let mut names = InstanceNames::new(ctx, module);
    let mut count = 0usize;
    for part in nets.parts {
        match part {
            Part::Constant { value, net } => {
                let loc = location(&[net]);
                let value = tie(ctx, value, loc);
                values.insert(net, value);
            }
            Part::Cell {
                def,
                inputs,
                outputs,
            } => {
                // The caller has made sure that each of them has a driver.
                let inputs = inputs.iter().filter_map(|net| values.get(net).copied());
                let inputs = inputs.collect();
                let cell = CellOp::new(ctx, library, &def, &names.next(), inputs)?;
                let driven: Vec<K> = outputs.iter().flatten().copied().collect();
                insert(ctx, cell.get_operation(), location(&driven));
                for (net, value) in outputs.iter().zip(cell.results(ctx)) {
                    if let Some(net) = net {
                        values.insert(*net, value);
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
            Source::Output(index) => {
                let net = nets.outputs.get(*index);
                match net.and_then(|net| values.get(net)) {
                    Some(value) => *value,
                    None => return arg_err!(module_loc, "nothing drives output {}", index),
                }
            }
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
