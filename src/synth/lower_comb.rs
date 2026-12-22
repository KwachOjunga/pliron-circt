//! Lowering of `comb` ops to `synth.and_inv`
//! (`docs/synth_dialect.md`, "Into `synth`, from `comb`").
//!
//! The lowering is local: each op becomes a few nodes that compute the same
//! function, inserted in its place with its location. Nodes stay as wide and
//! as n-ary as the op they come from. Splitting them into bits and into
//! two-operand nodes is a later pass (issue 013), so that it can choose the
//! tree shapes.

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
    verify_error,
};

use super::builder::{Builder, literals};
use crate::comb::CombFn;

/// Replace the bitwise `comb` ops in `block` by `synth.and_inv` nodes.
/// Returns the number of ops replaced.
///
/// Every other op is left as it is. Use [`check_form`](super::check_form) to
/// find what is still to be lowered. The result has redundant inverters,
/// which [`canonicalize_and_inv`](super::canonicalize_and_inv) removes.
///
/// The block must verify.
pub fn lower_comb_bitwise(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    let mut count = 0usize;
    for op in ops {
        if Operation::get_opid(op, ctx).dialect.as_ref() != "comb" {
            continue;
        }
        let Some(value) = lower_op(ctx, op)? else {
            continue;
        };
        let result = op.deref(ctx).get_result(0);
        result.replace_all_uses_with(ctx, &value);
        Operation::erase(op, ctx);
        count = count.saturating_add(1);
    }
    Ok(count)
}

/// Build the value of `op` out of nodes, or `None` if it is not bitwise.
fn lower_op(ctx: &mut Context, op: Ptr<Operation>) -> Result<Option<Value>> {
    let loc = op.deref(ctx).loc();
    let f = CombFn::decode(ctx, op).map_err(|e| verify_error!(loc.clone(), "{}", e))?;
    let operands: Vec<Value> = op.deref(ctx).operands().collect();
    let ty = op.deref(ctx).get_result(0).get_type(ctx);
    let mut b = Builder { ctx, at: op, loc };
    Ok(match f {
        CombFn::And => Some(b.and(&literals(&operands, false), ty)),
        CombFn::Not => Some(b.and(&literals(&operands, true), ty)),
        CombFn::Or => Some(b.or(&literals(&operands, false), ty)),
        CombFn::Xor => b.xor(operands, ty),
        CombFn::Mux => match operands[..] {
            [c, t, f] => Some(b.mux(c, t, f, ty)?),
            _ => None,
        },
        CombFn::All => {
            let bits = b.bits(&operands)?;
            Some(b.and(&literals(&bits, false), ty))
        }
        CombFn::Any => {
            let bits = b.bits(&operands)?;
            Some(b.or(&literals(&bits, false), ty))
        }
        CombFn::Parity => {
            let bits = b.bits(&operands)?;
            b.xor(bits, ty)
        }
        // Arithmetic, shifts and comparisons are issue 011. Routing stays.
        CombFn::Add
        | CombFn::Sub
        | CombFn::Mul
        | CombFn::DivU
        | CombFn::DivS
        | CombFn::ModU
        | CombFn::ModS
        | CombFn::Neg
        | CombFn::Shl
        | CombFn::ShrU
        | CombFn::ShrS
        | CombFn::ICmp(_)
        | CombFn::Concat
        | CombFn::Extract { .. }
        | CombFn::Replicate { .. } => None,
    })
}
