//! Mapping clock gates to cells (`docs/netlist_dialect.md`, "Clock gates").

use pliron::{
    builtin::op_interfaces::SymbolOpInterface,
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    value::Value,
    verify_err,
};

use super::{
    cell::CellOp,
    flops::{Role, smallest_clock_gate},
    library::LibraryOp,
    names::InstanceNames,
    tie::TieOp,
};
use crate::{hw::ModuleOp, seq::ClockGateOp};

/// Replace each `seq.clock_gate` in `module` by the smallest clock gate of `library`.
/// Returns how many there were.
///
/// The cell must sample its enable while the clock is low, as the op does, and the reader of
/// Liberty files takes no other. A pin for testing is tied to 0, so that only the enable
/// counts. A clock gate is never made of logic, as that could let a glitch through: without
/// a cell it is an error, and the module is not changed.
///
/// The instance for a clock `fast` is `fast_gate`, and `clock_gate` if it has no name.
pub fn map_clock_gates(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp) -> Result<usize> {
    let body = module.get_body(ctx);
    let gates: Vec<Ptr<Operation>> = body
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<ClockGateOp>(*op, ctx))
        .collect();
    let Some(first) = gates.first().copied() else {
        return Ok(0);
    };
    let Some((def, roles)) = smallest_clock_gate(ctx, library)? else {
        return verify_err!(
            first.deref(ctx).loc(),
            "library @{} has no clock gate to use",
            library.get_symbol_name(ctx)
        );
    };
    let mut names = InstanceNames::new(ctx, module);
    let mut off: Option<Value> = None;
    for op in &gates {
        let (clock, enable) = (op.deref(ctx).get_operand(0), op.deref(ctx).get_operand(1));
        let old = op.deref(ctx).get_result(0);
        let loc = op.deref(ctx).loc();
        let mut nets = vec![];
        for role in &roles {
            nets.push(match role {
                Role::Clock => clock,
                Role::Constant(level) => match off {
                    Some(net) => net,
                    None => {
                        let tie = TieOp::new(ctx, *level);
                        tie.get_operation().insert_before(ctx, *op);
                        tie.get_operation().deref_mut(ctx).set_loc(loc.clone());
                        *off.insert(tie.result(ctx))
                    }
                },
                _ => enable,
            });
        }
        let name = match old.given_name(ctx) {
            Some(name) => format!("{name}_gate"),
            None => "clock_gate".to_string(),
        };
        let cell = CellOp::new(ctx, library, &def, &names.named(&name), nets)?;
        cell.get_operation().insert_before(ctx, *op);
        cell.get_operation().deref_mut(ctx).set_loc(loc);
        let new = cell.get_operation().deref(ctx).get_result(0);
        new.set_name(ctx, old.given_name(ctx));
        old.replace_all_uses_with(ctx, &new);
        Operation::erase(*op, ctx);
    }
    Ok(gates.len())
}
