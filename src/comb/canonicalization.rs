//! Canonicalization and simplification rewrite rules for the `comb` dialect.
//!
//! Implements algebraic simplifications and canonical forms:
//! - Commutative operand ordering (constants normalized to the right)
//! - Subtraction by constant rewritten as addition of two's-complement negation
//! - Mux identity simplifications: `mux(c, v, v) -> v`, `mux(c, 1, 0) -> c`
//! - Identity element simplifications: `add(x, 0) -> x`, `mul(x, 1) -> x`, etc.
#![allow(unused)]
use core::num::NonZero;

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    utils::apint::APInt,
    value::Value,
};

use crate::{
    attr_utils::attr_u64,
    comb::{
        eval::{eval_neg, get_constant_value},
        ops::{AddOp, ExtractOp, MuxOp, ReplicateOp},
    },
    hw::ops::ConstantOp,
};

/// Result of attempting to canonicalize an operation.
#[derive(Debug, PartialEq, Eq)]
pub enum CanonicalizationResult {
    /// No change was made.
    Unchanged,
    /// The operation was simplified or normalized in-place.
    Modified,
    /// The operation's result was replaced by an existing SSA value.
    Replaced(Value),
}

/// Read the two operands of a binary-shaped op.
///
/// Returns `None` when the op does not have exactly two operands, so callers
/// skip the rewrite instead of panicking. The `Ref` is dropped before
/// returning, so callers may mutate the op afterwards.
fn binary_operands(ctx: &Context, op_ptr: Ptr<Operation>) -> Option<(Value, Value)> {
    let op = op_ptr.deref(ctx);
    if op.get_num_operands() != 2 {
        return None;
    }
    Some((op.get_operand(0), op.get_operand(1)))
}

/// Normalize commutative operands: constants are placed on the right (index 1).
pub fn canonicalize_commutative(ctx: &mut Context, op_ptr: Ptr<Operation>) -> bool {
    let id = Operation::get_opid(op_ptr, ctx);
    let is_commutative = id.dialect.as_ref() == "comb"
        && matches!(id.name.as_ref(), "add" | "mul" | "and" | "or" | "xor");
    if !is_commutative {
        return false;
    }
    let Some((opd0, opd1)) = binary_operands(ctx, op_ptr) else {
        return false;
    };
    let c0 = get_constant_value(ctx, opd0);
    let c1 = get_constant_value(ctx, opd1);

    // If lhs is constant and rhs is not, swap them to place constant on the right
    if c0.is_some() && c1.is_none() {
        Operation::replace_operand(op_ptr, ctx, 0, opd1);
        Operation::replace_operand(op_ptr, ctx, 1, opd0);
        true
    } else {
        false
    }
}

/// Simplify subtraction of a constant: `sub(x, C) -> add(x, -C)`.
pub fn canonicalize_sub_to_add(ctx: &mut Context, op_ptr: Ptr<Operation>) -> Option<AddOp> {
    let id = Operation::get_opid(op_ptr, ctx);
    let name_str: &str = id.name.as_ref();
    let dialect = id.dialect.as_ref();

    if name_str != "sub" || dialect != "comb" {
        return None;
    }
    let (lhs, rhs, res_ty) = {
        let op = op_ptr.clone().deref(ctx);
        if op.get_num_operands() != 2 {
            return None;
        }
        (
            op.get_operand(0),
            op.get_operand(1),
            op.get_result(0).get_type(ctx),
        )
    };

    let rhs_const = get_constant_value(ctx, rhs)?;

    // Compute two's-complement negation: -C
    let neg_c = eval_neg(&rhs_const).ok()?;
    let w = u32::try_from(neg_c.bw()).ok()?;
    let signless_ty = IntegerType::get(ctx, w, Signedness::Signless);
    let neg_attr = IntegerAttr::new(signless_ty, neg_c);
    let new_const = ConstantOp::new(ctx, neg_attr);
    new_const.get_operation().insert_before(ctx, op_ptr);
    let add_op_res = new_const.result(ctx);
    let add_op = AddOp::new(ctx, vec![lhs, add_op_res], res_ty);
    add_op.get_operation().insert_before(ctx, op_ptr);

    let old_res = op_ptr.deref(ctx).get_result(0);
    old_res.replace_some_uses_with(ctx, |_, _| true, &add_op.result(ctx));
    Operation::erase(op_ptr, ctx);

    Some(add_op)
}

/// Simplify `comb.mux`:
/// - `mux(c, v, v) -> v`
/// - `mux(c, 1, 0) -> c` (when c is i1, true is 1, false is 0)
pub fn canonicalize_mux(ctx: &mut Context, mux_op: MuxOp) -> Option<Value> {
    let op = mux_op.get_operation().deref(ctx);
    let cond = op.get_operand(0);
    let true_val = op.get_operand(1);
    let false_val = op.get_operand(2);

    // Rule 1: mux(c, v, v) -> v
    if true_val == false_val {
        return Some(true_val);
    }

    // Rule 2: mux(c, 1, 0) -> c (for i1)
    let c_true = get_constant_value(ctx, true_val);
    let c_false = get_constant_value(ctx, false_val);
    if let (Some(t_val), Some(f_val)) = (c_true, c_false) {
        let one_bit = NonZero::<usize>::MIN;
        if t_val.bw() == 1 && f_val.bw() == 1 {
            let one = APInt::uone(one_bit);
            let zero = APInt::zero(one_bit);
            if t_val == one && f_val == zero {
                return Some(cond);
            }
        }
    }

    None
}

/// Simplify identity elements:
/// - `add(x, 0) -> x`
/// - `mul(x, 1) -> x`
/// - `mul(x, 0) -> 0`
/// - `and(x, all_ones) -> x`
/// - `and(x, 0) -> 0`
/// - `or(x, 0) -> x`
/// - `xor(x, 0) -> x`
/// - `xor(x, x) -> 0`
/// - `extract(x, 0, W) where W == x.width -> x`
/// - `replicate(x, 1) -> x`
pub fn canonicalize_identities(ctx: &mut Context, op_ptr: Ptr<Operation>) -> Option<Value> {
    let id = Operation::get_opid(op_ptr, ctx);
    let name_str: &str = id.name.as_ref();
    let dialect = id.dialect.as_ref();

    match format!("{dialect}.{name_str}").as_str() {
        "comb.add" => {
            let (lhs, rhs) = binary_operands(ctx, op_ptr)?;
            if let Some(c) = get_constant_value(ctx, rhs)
                && c.is_zero()
            {
                return Some(lhs);
            }
            if let Some(c) = get_constant_value(ctx, lhs)
                && c.is_zero()
            {
                return Some(rhs);
            }
        }
        "comb.mul" => {
            let (lhs, rhs) = binary_operands(ctx, op_ptr)?;
            let w = NonZero::new(
                lhs.get_type(ctx)
                    .deref(ctx)
                    .downcast_ref::<IntegerType>()?
                    .width() as usize,
            )?;
            let one = APInt::uone(w);
            if let Some(c) = get_constant_value(ctx, rhs) {
                if c == one {
                    return Some(lhs);
                }
                if c.is_zero() {
                    return Some(rhs);
                }
            }
            if let Some(c) = get_constant_value(ctx, lhs) {
                if c == one {
                    return Some(rhs);
                }
                if c.is_zero() {
                    return Some(lhs);
                }
            }
        }
        "comb.and" => {
            let (lhs, rhs) = binary_operands(ctx, op_ptr)?;
            let w = NonZero::new(
                lhs.get_type(ctx)
                    .deref(ctx)
                    .downcast_ref::<IntegerType>()?
                    .width() as usize,
            )?;
            let all_ones = APInt::umax(w);
            if let Some(c) = get_constant_value(ctx, rhs) {
                if c == all_ones {
                    return Some(lhs);
                }
                if c.is_zero() {
                    return Some(rhs);
                }
            }
            if let Some(c) = get_constant_value(ctx, lhs) {
                if c == all_ones {
                    return Some(rhs);
                }
                if c.is_zero() {
                    return Some(lhs);
                }
            }
        }
        "comb.or" => {
            let (lhs, rhs) = binary_operands(ctx, op_ptr)?;
            if let Some(c) = get_constant_value(ctx, rhs)
                && c.is_zero()
            {
                return Some(lhs);
            }
            if let Some(c) = get_constant_value(ctx, lhs)
                && c.is_zero()
            {
                return Some(rhs);
            }
        }
        "comb.xor" => {
            let (lhs, rhs) = binary_operands(ctx, op_ptr)?;
            // xor(x, x) -> 0
            if lhs == rhs {
                let w = lhs
                    .get_type(ctx)
                    .deref(ctx)
                    .downcast_ref::<IntegerType>()?
                    .width();
                let zero_attr = IntegerAttr::new(
                    IntegerType::get(ctx, w, Signedness::Signless),
                    APInt::zero(NonZero::new(w as usize)?),
                );
                let zero_const = ConstantOp::new(ctx, zero_attr);
                zero_const.get_operation().insert_before(ctx, op_ptr);
                return Some(zero_const.result(ctx));
            }
            if let Some(c) = get_constant_value(ctx, rhs)
                && c.is_zero()
            {
                return Some(lhs);
            }
            if let Some(c) = get_constant_value(ctx, lhs)
                && c.is_zero()
            {
                return Some(rhs);
            }
        }
        "comb.extract" => {
            let ext = Operation::get_op::<ExtractOp>(op_ptr, ctx)?;
            let low_bit = attr_u64(ctx, &ext.low_bit(ctx).ok()?)?;
            let in_w = ext
                .val(ctx)
                .get_type(ctx)
                .deref(ctx)
                .downcast_ref::<IntegerType>()?
                .width();
            let res_w = ext
                .result(ctx)
                .get_type(ctx)
                .deref(ctx)
                .downcast_ref::<IntegerType>()?
                .width();
            if low_bit == 0 && in_w == res_w {
                return Some(ext.val(ctx));
            }
        }
        "comb.replicate" => {
            let rep = Operation::get_op::<ReplicateOp>(op_ptr, ctx)?;
            // A count that does not fit in 64 bits must not read as its low bits.
            let count = attr_u64(ctx, &rep.count(ctx).ok()?)?;
            if count == 1 {
                return Some(rep.val(ctx));
            }
        }
        _ => {}
    }

    None
}

/// Driver that applies canonicalization passes across an entire basic block.
///
/// Returns the number of simplifications performed.
pub fn canonicalize_block(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    let mut count: usize = 0;
    let mut changed = true;

    while changed {
        changed = false;
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();

        for op_ptr in ops {
            // Check if op is still in the block
            if op_ptr.deref(ctx).get_parent_block() != Some(block) {
                continue;
            }

            // 1. Commutative normalization
            if canonicalize_commutative(ctx, op_ptr) {
                changed = true;
                count = count.saturating_add(1);
            }

            // 2. Identity simplifications
            if let Some(replacement) = canonicalize_identities(ctx, op_ptr) {
                let res = op_ptr.deref(ctx).get_result(0);
                res.replace_some_uses_with(ctx, |_, _| true, &replacement);
                Operation::erase(op_ptr, ctx);
                changed = true;
                count = count.saturating_add(1);
                continue;
            }

            // 3. Mux simplifications
            if let Some(mux_op) = Operation::get_op::<MuxOp>(op_ptr, ctx)
                && let Some(replacement) = canonicalize_mux(ctx, mux_op)
            {
                let res = op_ptr.deref(ctx).get_result(0);
                res.replace_some_uses_with(ctx, |_, _| true, &replacement);
                Operation::erase(op_ptr, ctx);
                changed = true;
                count = count.saturating_add(1);
                continue;
            }

            // 4. Sub to add rewriting
            if canonicalize_sub_to_add(ctx, op_ptr).is_some() {
                changed = true;
                count = count.saturating_add(1);
                continue;
            }
        }
    }

    Ok(count)
}

#[cfg(test)]
mod tests {
    //! Regression tests for audit findings C1, M12 and H9
    //! (`docs/soundness_audit.md`).

    use super::*;
    use crate::{
        comb::ops::{AndOp, MulOp, SubOp},
        hw::ops::{OutputOp, WireOp},
        test_support::{apint, arg, constant, context, int_ty, module},
    };

    fn append(ctx: &Context, body: Ptr<BasicBlock>, op: &impl Op) {
        op.get_operation().insert_at_back(body, ctx);
    }

    /// C1: rewrites used to never fire because the op name had no dialect prefix.
    #[test]
    fn commutative_ops_move_constants_to_the_right() {
        let mut ctx = context();
        let i8t = int_ty(&ctx, 8);
        let (_m, body) = module(&mut ctx, "t", vec![i8t]);
        let x = arg(&ctx, body, 0);
        let k = constant(&mut ctx, body, 8, 3);
        let mul = MulOp::new(&mut ctx, vec![k, x], i8t);
        append(&ctx, body, &mul);
        assert!(canonicalize_commutative(&mut ctx, mul.get_operation()));
        let op = mul.get_operation().deref(&ctx);
        assert_eq!(op.get_num_operands(), 2, "swap must replace, not insert");
        assert_eq!((op.get_operand(0), op.get_operand(1)), (x, k));
    }

    #[test]
    fn add_of_zero_is_its_other_operand() {
        let mut ctx = context();
        let i8t = int_ty(&ctx, 8);
        let (_m, body) = module(&mut ctx, "t", vec![i8t]);
        let x = arg(&ctx, body, 0);
        let zero = constant(&mut ctx, body, 8, 0);
        let add = AddOp::new(&mut ctx, vec![x, zero], i8t);
        append(&ctx, body, &add);
        assert_eq!(
            canonicalize_identities(&mut ctx, add.get_operation()),
            Some(x)
        );
    }

    #[test]
    fn sub_of_a_constant_becomes_add_of_its_negation() {
        let mut ctx = context();
        let i8t = int_ty(&ctx, 8);
        let (_m, body) = module(&mut ctx, "t", vec![i8t]);
        let x = arg(&ctx, body, 0);
        let k = constant(&mut ctx, body, 8, 1);
        let sub = SubOp::new(&mut ctx, x, k, i8t);
        append(&ctx, body, &sub);
        let add = canonicalize_sub_to_add(&mut ctx, sub.get_operation()).expect("rewrite fires");
        let rhs = get_constant_value(&ctx, add.rhs(&ctx)).expect("constant rhs");
        assert_eq!(rhs, apint(8, 0xFF), "x - 1 must become x + 0xFF");
    }

    /// End to end through the block driver: `sub(x, 0)` folds away to `x`.
    #[test]
    fn block_driver_simplifies_and_keeps_ir_valid() {
        let mut ctx = context();
        let i8t = int_ty(&ctx, 8);
        let (m, body) = module(&mut ctx, "t", vec![i8t]);
        let x = arg(&ctx, body, 0);
        let zero = constant(&mut ctx, body, 8, 0);
        let sub = SubOp::new(&mut ctx, x, zero, i8t);
        append(&ctx, body, &sub);
        let diff = sub.result(&ctx);
        let wire = WireOp::new(&mut ctx, "keep".to_string().into(), diff);
        append(&ctx, body, &wire);
        let out = wire.result(&ctx);
        let output = OutputOp::new(&mut ctx, vec![out]);
        append(&ctx, body, &output);
        m.declare_numbered_outputs(&ctx).unwrap();
        assert!(canonicalize_block(&mut ctx, body).unwrap() > 0);
        assert_eq!(wire.input(&ctx), x);
        assert!(pliron::op::verify_op(&m, &ctx).is_ok());
    }

    /// M12: single-operand and/or/xor verify, so rewrites must skip them.
    #[test]
    fn single_operand_bitwise_ops_do_not_panic() {
        let mut ctx = context();
        let i8t = int_ty(&ctx, 8);
        let (_m, body) = module(&mut ctx, "t", vec![i8t]);
        let x = arg(&ctx, body, 0);
        let and = AndOp::new(&mut ctx, vec![x], i8t);
        append(&ctx, body, &and);
        assert!(!canonicalize_commutative(&mut ctx, and.get_operation()));
        assert_eq!(canonicalize_identities(&mut ctx, and.get_operation()), None);
    }

    /// H9: `count` is read with `to_u64()`, so 2^64 + 1 is treated as 1.
    #[test]
    fn replicate_count_is_not_truncated() {
        let mut ctx = context();
        let i4t = int_ty(&ctx, 4);
        let (_m, body) = module(&mut ctx, "t", vec![i4t]);
        let x = arg(&ctx, body, 0);
        let count_ty = IntegerType::get(&ctx, 128, Signedness::Signless);
        let count = IntegerAttr::new(count_ty, apint(128, (1u128 << 64) + 1));
        let rep = ReplicateOp::new(&mut ctx, x, count, i4t);
        append(&ctx, body, &rep);
        assert_eq!(canonicalize_identities(&mut ctx, rep.get_operation()), None);
    }
}
