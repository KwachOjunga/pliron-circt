//! Synchronous resets as logic.

use pliron::{
    basic_block::BasicBlock,
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
};

use super::{
    builder::{Builder, index_attr},
    ops::Literal,
};
use crate::{
    comb::{ReplicateOp, types::get_integer_width},
    seq::{CompRegOp, FirRegOp, FromResetOp},
};

/// Replace each `seq.firreg` in `block` that has a synchronous reset by a
/// `seq.compreg`, with the reset as logic in front of it:
///
/// ```text
/// next = active ? reset_value : input
/// ```
///
/// Returns how many there were. Registers with an asynchronous reset stay as
/// they are, because that reset does not wait for a clock edge.
///
/// This is for a library without flops that have a synchronous reset, which is
/// the usual kind. Before technology mapping, the logic can still be merged
/// with what is around it. The block must be in
/// [`Form::Synth`](super::Form::Synth) and stays in it, but is no longer
/// bit-blasted: [`lower_to_strict_aig`](super::lower_to_strict_aig) comes next.
pub fn lower_sync_resets(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    let mut registers = Vec::new();
    for op in block.deref(ctx).iter(ctx) {
        if let Some(reg) = Operation::get_op::<FirRegOp>(op, ctx)
            && !reg.is_async_reset(ctx)?
        {
            let active_low = String::from(reg.reset_polarity(ctx)?) == "active_low";
            let width = get_integer_width(ctx, reg.result(ctx).get_type(ctx))?;
            registers.push((reg, active_low, width));
        }
    }
    for (reg, active_low, width) in &registers {
        lower(ctx, reg, *active_low, *width);
    }
    Ok(registers.len())
}

fn lower(ctx: &mut Context, reg: &FirRegOp, active_low: bool, width: u32) {
    let at = reg.get_operation();
    let loc = at.deref(ctx).loc();
    let (old, input, value) = (reg.result(ctx), reg.input(ctx), reg.reset_value(ctx));
    let (clock, ty) = (reg.clock(ctx), old.get_type(ctx));
    let level = FromResetOp::new(ctx, reg.reset(ctx));
    let mut b = Builder {
        ctx,
        at,
        loc,
        options: super::LowerOptions::default(),
    };
    let mut level: Value = b.insert(&level);
    if width != 1 {
        let count = index_attr(b.ctx, width);
        let replicate = ReplicateOp::new(b.ctx, level, count, ty);
        level = b.insert(&replicate);
    }
    let active: Literal = (level, active_low);
    // (input | (active & value)) & ~(active & ~value). In this form a bit whose
    // reset value is constant is left with one AND, for either value.
    let set = b.and(&[active, (value, false)], ty);
    let clear = b.and(&[active, (value, true)], ty);
    let neither = b.and(&[(input, true), (set, true)], ty);
    let next = b.and(&[(neither, true), (clear, true)], ty);
    let new = CompRegOp::new(b.ctx, clock, next, ty);
    let new = b.insert(&new);
    let name = old.given_name(ctx);
    new.set_name(ctx, name);
    old.replace_all_uses_with(ctx, &new);
    Operation::erase(at, ctx);
}
