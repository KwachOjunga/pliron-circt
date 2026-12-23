//! Names for the instances that a mapper makes.

use std::collections::HashSet;

use pliron::{context::Context, linked_list::ContainsLinkedList, operation::Operation};

use super::{cell::CellOp, tie::TieOp};
use crate::hw::{InstanceOp, ModuleOp};

/// Gives out names that no other instance in the module has. Cells, ties and
/// instances of modules share them, and in Verilog also ports, so the names of
/// the ports of the module are not given out either.
pub(super) struct InstanceNames {
    taken: HashSet<String>,
    next: usize,
}

impl InstanceNames {
    pub fn new(ctx: &Context, module: &ModuleOp) -> Self {
        let body = module.get_body(ctx);
        let taken = body.deref(ctx).iter(ctx).filter_map(|op| {
            if let Some(cell) = Operation::get_op::<CellOp>(op, ctx) {
                return cell.instance(ctx).ok();
            }
            if let Some(tie) = Operation::get_op::<TieOp>(op, ctx) {
                return tie.instance(ctx);
            }
            let instance = Operation::get_op::<InstanceOp>(op, ctx)?;
            instance.instance_name(ctx).ok().map(String::from)
        });
        let mut taken: HashSet<String> = taken.collect();
        if let Ok(ports) = module.ports(ctx) {
            let ports = ports.inputs.into_iter().chain(ports.outputs);
            taken.extend(ports.map(|p| p.name.to_string()));
        }
        InstanceNames { taken, next: 0 }
    }

    /// The next of `u0`, `u1` and so on.
    pub fn next(&mut self) -> String {
        loop {
            let name = format!("u{}", self.next);
            self.next = self.next.saturating_add(1);
            if self.taken.insert(name.clone()) {
                return name;
            }
        }
    }

    /// `name`, with a number if it is taken.
    pub fn named(&mut self, name: &str) -> String {
        let mut new = name.to_string();
        let mut number = 1usize;
        while !self.taken.insert(new.clone()) {
            new = format!("{name}_{number}");
            number = number.saturating_add(1);
        }
        new
    }
}
