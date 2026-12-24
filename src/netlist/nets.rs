//! The nets of a mapped netlist, without the wiring that only names them again.

use pliron::{
    builtin::types::IntegerType,
    context::Context,
    location::Located,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err, verify_error,
};

use crate::{
    comb::{CombFn, ConcatOp, ExtractOp},
    seq::{FromResetOp, ToResetOp},
};

/// One bit of a value that is not made of other values: an input port, or a
/// result of a cell, a tie or an instance.
pub(super) type Net = (Value, usize);

/// The nets of `value`, from the lowest bit up.
pub(super) fn nets(ctx: &Context, value: Value) -> Result<Vec<Net>> {
    let width = width(ctx, value.get_type(ctx));
    (0..width).map(|bit| net(ctx, value, bit)).collect()
}

/// The nets of `value`, from the highest bit down.
pub(super) fn nets_down(ctx: &Context, value: Value) -> Result<Vec<Net>> {
    let mut nets = nets(ctx, value)?;
    nets.reverse();
    Ok(nets)
}

/// The number of bits of a type that [`check_netlist`](super::check_netlist)
/// allows on a net.
pub(super) fn width(ctx: &Context, ty: TypeHandle) -> usize {
    let ty = ty.deref(ctx);
    ty.downcast_ref::<IntegerType>()
        .map_or(1, |t| t.width() as usize)
}

/// Follow the wiring from bit `bit` of `value` to the net.
fn net(ctx: &Context, mut value: Value, mut bit: usize) -> Result<Net> {
    while let Some(op) = value.defining_op() {
        if Operation::is_op::<FromResetOp>(op, ctx) || Operation::is_op::<ToResetOp>(op, ctx) {
            value = op.deref(ctx).get_operand(0);
        } else if let Some(extract) = Operation::get_op::<ExtractOp>(op, ctx) {
            let Ok(CombFn::Extract { low_bit, .. }) = CombFn::decode(ctx, op) else {
                return verify_err!(op.deref(ctx).loc(), "comb.extract without its bits");
            };
            bit = bit.saturating_add(low_bit);
            value = extract.val(ctx);
        } else if Operation::is_op::<ConcatOp>(op, ctx) {
            // The first operand is the highest.
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            let mut part = None;
            for operand in operands.into_iter().rev() {
                let width = width(ctx, operand.get_type(ctx));
                if bit < width {
                    part = Some(operand);
                    break;
                }
                bit = bit.saturating_sub(width);
            }
            value = part
                .ok_or_else(|| verify_error!(op.deref(ctx).loc(), "comb.concat is too narrow"))?;
        } else {
            break;
        }
    }
    Ok((value, bit))
}
