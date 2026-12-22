//! Removal of `hw.wire`, which is not part of `synth` form.

use pliron::{
    basic_block::BasicBlock,
    common_traits::Named,
    context::{Context, Ptr},
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    result::Result,
};

use crate::hw::{WireOp, cycles::check_comb_cycles};

/// Replace every `hw.wire` in `block` by the value it names. Returns the
/// number of wires removed.
///
/// A wire has no logic, so no value changes. Its name moves to the value it
/// was given, if that has no name yet and the name is an identifier. This is
/// how a register keeps the name of its variable. Other names are lost, as
/// are the names of `comb` results once those are lowered.
///
/// The block must verify. In particular a combinational cycle is an error.
pub fn remove_wires(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    // A wire that feeds itself has no value to be replaced by.
    check_comb_cycles(ctx, block)?;
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    let mut count = 0usize;
    for op in ops {
        let Some(wire) = Operation::get_op::<WireOp>(op, ctx) else {
            continue;
        };
        let source = op.deref(ctx).get_operand(0);
        if source.given_name(ctx).is_none()
            && let Ok(name) = Identifier::try_from(String::from(wire.name(ctx)?))
        {
            source.set_name(ctx, Some(name));
        }
        wire.result(ctx).replace_all_uses_with(ctx, &source);
        Operation::erase(op, ctx);
        count = count.saturating_add(1);
    }
    Ok(count)
}
