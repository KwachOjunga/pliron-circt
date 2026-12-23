//! Builds the ops that replace one `comb` op.

use awint::bw;
use pliron::{
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    location::{Located, Location},
    op::Op,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
    value::Value,
};

use super::{
    lower_arith::LowerOptions,
    ops::{AndInvOp, Literal},
};
use crate::comb::{ExtractOp, ReplicateOp, types::get_integer_width};

pub(super) fn literals(values: &[Value], inverted: bool) -> Vec<Literal> {
    values.iter().map(|v| (*v, inverted)).collect()
}

/// An `i32` attribute, for a bit position or a count.
pub(crate) fn index_attr(ctx: &Context, value: u32) -> IntegerAttr {
    let ty = IntegerType::get(ctx, u32::BITS, Signedness::Signless);
    IntegerAttr::new(ty, APInt::from_u32(value, bw(u32::BITS as usize)))
}

/// Inserts the ops that replace one `comb` op.
pub(super) struct Builder<'a> {
    pub(super) ctx: &'a mut Context,
    /// The op being replaced. New ops go before it.
    pub(super) at: Ptr<Operation>,
    pub(super) loc: Location,
    pub(super) options: LowerOptions,
}

impl Builder<'_> {
    pub(super) fn insert(&mut self, op: &impl Op) -> Value {
        let op = op.get_operation();
        op.deref_mut(self.ctx).set_loc(self.loc.clone());
        op.insert_before(self.ctx, self.at);
        op.deref(self.ctx).get_result(0)
    }

    pub(super) fn and(&mut self, literals: &[Literal], ty: TypeHandle) -> Value {
        let node = AndInvOp::new(self.ctx, literals, ty);
        self.insert(&node)
    }

    /// Every bit of `values`, as `i1` values.
    pub(super) fn bits(&mut self, values: &[Value]) -> Result<Vec<Value>> {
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
    pub(super) fn mux(&mut self, c: Value, t: Value, f: Value, ty: TypeHandle) -> Result<Value> {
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
    pub(super) fn xor(&mut self, mut values: Vec<Value>, ty: TypeHandle) -> Option<Value> {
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
    pub(super) fn or(&mut self, literals: &[Literal], ty: TypeHandle) -> Value {
        let inverted: Vec<Literal> = literals.iter().map(|(v, inv)| (*v, !inv)).collect();
        let nor = self.and(&inverted, ty);
        self.and(&[(nor, true)], ty)
    }
}
