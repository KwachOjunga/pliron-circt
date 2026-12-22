//! Lowering of `comb` ops to `synth.and_inv`
//! (`docs/synth_dialect.md`, "Into `synth`, from `comb`").
//!
//! The lowering is local: each op becomes a few nodes that compute the same
//! function, inserted in its place with its location. Nodes stay as wide and
//! as n-ary as the op they come from. Splitting them into bits and into
//! two-operand nodes is a later pass (issue 013), so that it can choose the
//! tree shapes.

use awint::bw;
use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::Op,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
    value::Value,
    verify_error,
};

use super::ops::{AndInvOp, Literal};
use crate::comb::{CombFn, ExtractOp, ReplicateOp, types::get_integer_width};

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

fn literals(values: &[Value], inverted: bool) -> Vec<Literal> {
    values.iter().map(|v| (*v, inverted)).collect()
}

/// An `i32` attribute, for a bit position or a count.
fn index_attr(ctx: &Context, value: u32) -> IntegerAttr {
    let ty = IntegerType::get(ctx, u32::BITS, Signedness::Signless);
    IntegerAttr::new(ty, APInt::from_u32(value, bw(u32::BITS as usize)))
}

/// Inserts the ops that replace one `comb` op.
struct Builder<'a> {
    ctx: &'a mut Context,
    /// The op being replaced. New ops go before it.
    at: Ptr<Operation>,
    loc: Location,
}

impl Builder<'_> {
    fn insert(&mut self, op: &impl Op) -> Value {
        let op = op.get_operation();
        op.deref_mut(self.ctx).set_loc(self.loc.clone());
        op.insert_before(self.ctx, self.at);
        op.deref(self.ctx).get_result(0)
    }

    fn and(&mut self, literals: &[Literal], ty: TypeHandle) -> Value {
        let node = AndInvOp::new(self.ctx, literals, ty);
        self.insert(&node)
    }

    /// Every bit of `values`, as `i1` values.
    fn bits(&mut self, values: &[Value]) -> Result<Vec<Value>> {
        let i1: TypeHandle = IntegerType::get(self.ctx, 1, Signedness::Signless).into();
        let mut bits = Vec::new();
        for v in values {
            let width = get_integer_width(self.ctx, v.get_type(self.ctx))?;
            if width == 1 {
                bits.push(*v);
                continue;
            }
            for low in 0..width {
                let low = index_attr(self.ctx, low);
                let extract = ExtractOp::new(self.ctx, *v, low, i1);
                bits.push(self.insert(&extract));
            }
        }
        Ok(bits)
    }

    /// `~(c & ~t) & ~(~c & ~f)`, with `c` replicated to the width of `t`.
    fn mux(&mut self, c: Value, t: Value, f: Value, ty: TypeHandle) -> Result<Value> {
        let width = get_integer_width(self.ctx, ty)?;
        let c = if width == 1 {
            c
        } else {
            let count = index_attr(self.ctx, width);
            let replicate = ReplicateOp::new(self.ctx, c, count, ty);
            self.insert(&replicate)
        };
        let not_t = self.and(&[(c, false), (t, true)], ty);
        let not_f = self.and(&[(c, true), (f, true)], ty);
        Ok(self.and(&[(not_t, true), (not_f, true)], ty))
    }

    /// `~(a & b) & ~(~a & ~b)`: three nodes for each bit.
    fn xor2(&mut self, a: Value, b: Value, ty: TypeHandle) -> Value {
        let both = self.and(&[(a, false), (b, false)], ty);
        let neither = self.and(&[(a, true), (b, true)], ty);
        self.and(&[(both, true), (neither, true)], ty)
    }

    /// A balanced tree of two-operand XORs, or `None` without values. XOR is
    /// not an AND of literals, so it has no n-ary node.
    fn xor(&mut self, mut values: Vec<Value>, ty: TypeHandle) -> Option<Value> {
        while values.len() > 1 {
            values = values
                .chunks(2)
                .filter_map(|pair| match *pair {
                    [a, b] => Some(self.xor2(a, b, ty)),
                    _ => pair.first().copied(),
                })
                .collect();
        }
        values.first().copied()
    }

    /// `~(~l_0 & ~l_1 & ...)`
    fn or(&mut self, literals: &[Literal], ty: TypeHandle) -> Value {
        let inverted: Vec<Literal> = literals.iter().map(|(v, inv)| (*v, !inv)).collect();
        let nor = self.and(&inverted, ty);
        self.and(&[(nor, true)], ty)
    }
}
