//! Lowering of `comb` ops to `synth.and_inv`
//! (`docs/synth_dialect.md`, "Into `synth`, from `comb`").
//!
//! The lowering is local: each op becomes a few nodes that compute the same
//! function, inserted in its place with its location. Nodes stay as wide and
//! as n-ary as the op they come from. Splitting them into bits and into
//! two-operand nodes is a later pass (`lower_to_strict_aig`), so that it can
//! choose the tree shapes.

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
    verify_err, verify_error,
};

use super::{
    builder::{Builder, literals},
    lower_arith::{Bit, LowerOptions},
};
use crate::comb::CombFn;

/// Replace the `comb` ops in `block`, other than routing (`concat`, `extract`
/// and `replicate`), by `synth.and_inv` nodes. Returns the number of ops
/// replaced.
///
/// Bitwise ops stay as wide as they are. The others become networks of `i1`
/// nodes, whose structure `options` chooses.
///
/// The result has redundant nodes, which
/// [`canonicalize_and_inv`](super::canonicalize_and_inv) removes. A module
/// without memories and wires is then in [`Form::Synth`](super::Form::Synth).
///
/// The block must verify.
pub fn lower_comb(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    options: LowerOptions,
) -> Result<usize> {
    lower_block(ctx, block, Some(options))
}

/// Replace only the bitwise `comb` ops in `block` by `synth.and_inv` nodes.
/// Returns the number of ops replaced.
///
/// Every other op is left as it is. Use [`check_form`](super::check_form) to
/// find what is still to be lowered. The result has redundant inverters,
/// which [`canonicalize_and_inv`](super::canonicalize_and_inv) removes.
///
/// The block must verify.
pub fn lower_comb_bitwise(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    lower_block(ctx, block, None)
}

/// Without `arithmetic`, only the bitwise ops are lowered.
fn lower_block(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    arithmetic: Option<LowerOptions>,
) -> Result<usize> {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    let mut count = 0usize;
    for op in ops {
        if Operation::get_opid(op, ctx).dialect.as_ref() != "comb" {
            continue;
        }
        let Some(value) = lower_op(ctx, op, arithmetic)? else {
            continue;
        };
        let result = op.deref(ctx).get_result(0);
        result.replace_all_uses_with(ctx, &value);
        Operation::erase(op, ctx);
        count = count.saturating_add(1);
    }
    Ok(count)
}

/// Build the value of `op` out of nodes, or `None` if it is to stay.
fn lower_op(
    ctx: &mut Context,
    op: Ptr<Operation>,
    arithmetic: Option<LowerOptions>,
) -> Result<Option<Value>> {
    let loc = op.deref(ctx).loc();
    let f = CombFn::decode(ctx, op).map_err(|e| verify_error!(loc.clone(), "{}", e))?;
    let operands: Vec<Value> = op.deref(ctx).operands().collect();
    let ty = op.deref(ctx).get_result(0).get_type(ctx);
    let mut b = Builder {
        ctx,
        at: op,
        loc,
        options: arithmetic.unwrap_or_default(),
    };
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
        _ if arithmetic.is_some() => return lower_arithmetic(&mut b, f, &operands),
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

/// Build an op whose result bits depend on operand bits in other positions.
fn lower_arithmetic(b: &mut Builder, f: CombFn, operands: &[Value]) -> Result<Option<Value>> {
    if matches!(
        f,
        CombFn::Concat | CombFn::Extract { .. } | CombFn::Replicate { .. }
    ) {
        return Ok(None);
    }
    let words = operands
        .iter()
        .map(|v| b.split(*v))
        .collect::<Result<Vec<_>>>()?;
    let bits = match (f, &words[..]) {
        (CombFn::Add, [x, y]) => b.add(x, y, Bit::Const(false)).0,
        (CombFn::Sub, [x, y]) => b.sub(x, y).0,
        (CombFn::Neg, [x]) => b.neg(x),
        (CombFn::Mul, [x, y]) => b.mul(x, y),
        (CombFn::DivU, [x, y]) => b.divu(x, y),
        (CombFn::ModU, [x, y]) => b.modu(x, y),
        (CombFn::DivS, [x, y]) => b.divs(x, y),
        (CombFn::ModS, [x, y]) => b.mods(x, y),
        (CombFn::ICmp(predicate), [x, y]) => vec![b.compare(predicate, x, y)],
        (CombFn::Shl, [x, amount]) => b.shift(x, amount, true, Bit::Const(false)),
        (CombFn::ShrU, [x, amount]) => b.shift(x, amount, false, Bit::Const(false)),
        (CombFn::ShrS, [x, amount]) => {
            let sign = x.last().copied().unwrap_or(Bit::Const(false));
            b.shift(x, amount, false, sign)
        }
        _ => {
            return verify_err!(
                b.loc.clone(),
                "comb op {:?} with {} operands has no lowering",
                f,
                operands.len()
            );
        }
    };
    b.join(&bits).map(Some)
}
