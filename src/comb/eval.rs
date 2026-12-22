//! Executable bit-level semantics, evaluation, and constant folding for `comb` operations.
//!
//! Provides mathematically precise evaluation matching the hardware specification:
//! - Modular overflow for `add`, `sub`, `mul`
//! - Signed vs unsigned division and remainder (`divu`, `divs`, `modu`, `mods`)
//! - Explicit undefined handling for division and remainder by zero (never guessed)
//! - Shifts with amounts >= width (0 for logical, sign-extension for arithmetic)
//! - Bit-exact ordering for concatenation (first operand high, last operand low)
//! - Bit slice extraction and replication
#![allow(unused)]
use core::num::NonZero;

use pliron::{
    builtin::types::IntegerType,
    context::{Context, Ptr},
    operation::Operation,
    r#type::Typed,
    utils::apint::APInt,
    value::Value,
};

use pliron::builtin::attributes::IntegerAttr;

use crate::{
    attr_utils::attr_u64,
    comb::ops::{ExtractOp, ICmpOp, ICmpPredicate, ReplicateOp},
    hw::ops::ConstantOp,
};

/// Errors encountered during evaluation of combinational operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvalError {
    /// Division by zero is undefined in hardware and cannot be folded.
    DivisionByZero,
    /// Remainder by zero is undefined in hardware and cannot be folded.
    RemainderByZero,
    /// Bitwidth mismatch between operands or results.
    BitWidthMismatch(String),
    /// An operation requires non-zero bitwidth.
    ZeroWidth,
    /// Extraction or slice bounds exceeded the input width.
    OutOfBounds(String),
    /// An empty operand list was passed to a variadic operation.
    EmptyOperands,
    /// The operation has the wrong number of operands for its kind.
    OperandCount(String),
    /// A required attribute is missing or malformed.
    MissingAttribute(String),
    /// Unknown or unsupported operation.
    UnsupportedOperation(String),
}

impl core::fmt::Display for EvalError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::DivisionByZero => write!(f, "division by zero is undefined"),
            Self::RemainderByZero => write!(f, "remainder by zero is undefined"),
            Self::BitWidthMismatch(msg) => write!(f, "bitwidth mismatch: {}", msg),
            Self::ZeroWidth => write!(f, "bitwidth must be greater than zero"),
            Self::OutOfBounds(msg) => write!(f, "out of bounds: {}", msg),
            Self::EmptyOperands => write!(f, "empty operands list"),
            Self::OperandCount(msg) => write!(f, "operand count: {}", msg),
            Self::MissingAttribute(msg) => write!(f, "missing attribute: {}", msg),
            Self::UnsupportedOperation(name) => write!(f, "unsupported operation: {}", name),
        }
    }
}

impl core::error::Error for EvalError {}

// -----------------------------------------------------------------------------
// Helpers
// -----------------------------------------------------------------------------

fn width(w: usize) -> Result<NonZero<usize>, EvalError> {
    NonZero::new(w).ok_or(EvalError::ZeroWidth)
}

fn one_bit(value: bool) -> APInt {
    let w = NonZero::<usize>::MIN;
    if value {
        APInt::uone(w)
    } else {
        APInt::zero(w)
    }
}

fn same_width(lhs: &APInt, rhs: &APInt, op: &str) -> Result<(), EvalError> {
    if lhs.bw() == rhs.bw() {
        Ok(())
    } else {
        Err(EvalError::BitWidthMismatch(format!(
            "{op} operands must have equal width"
        )))
    }
}

/// `amount` as a `usize` if it is less than `val`'s width, otherwise `None`.
///
/// pliron's shifts read the amount with `to_usize()`, which truncates amounts
/// that do not fit in a machine word. Comparing in `APInt` first avoids that.
fn shift_amount(val: &APInt, amount: &APInt) -> Result<Option<usize>, EvalError> {
    let bw = width(val.bw())?;
    // `bw < 2^bw` for every `bw >= 1`, so the width always fits in itself.
    let limit = APInt::from_usize(bw.get(), bw);
    if amount.uge(&limit) {
        Ok(None)
    } else {
        Ok(Some(amount.to_usize()))
    }
}

/// `val` shifted left by `bits` and widened to `total`, used to place fields.
fn place(val: &APInt, bits: usize, total: NonZero<usize>) -> APInt {
    val.zext(total).shl(&APInt::from_usize(bits, total))
}

fn fold_bitwise(
    inputs: &[&APInt],
    op: &str,
    f: impl Fn(&APInt, &APInt) -> APInt,
) -> Result<APInt, EvalError> {
    let (first, rest) = inputs.split_first().ok_or(EvalError::EmptyOperands)?;
    rest.iter().try_fold((*first).clone(), |acc, opd| {
        same_width(&acc, opd, op)?;
        Ok(f(&acc, opd))
    })
}

// -----------------------------------------------------------------------------
// Bit-level Evaluation Functions
// -----------------------------------------------------------------------------

/// Evaluate `comb.add`: $(lhs + rhs) \pmod{2^W}$.
pub fn eval_add(lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "add")?;
    Ok(lhs.add(rhs))
}

/// Evaluate `comb.sub`: $(lhs - rhs) \pmod{2^W}$.
pub fn eval_sub(lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "sub")?;
    Ok(lhs.sub(rhs))
}

/// Evaluate `comb.mul`: $(lhs \times rhs) \pmod{2^W}$.
pub fn eval_mul(lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "mul")?;
    Ok(lhs.mul(rhs))
}

/// Evaluate `comb.divu`: Unsigned division.
///
/// Returns `Err(EvalError::DivisionByZero)` if divisor is zero, preserving undefined behavior.
pub fn eval_divu(lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "divu")?;
    if rhs.is_zero() {
        return Err(EvalError::DivisionByZero);
    }
    Ok(lhs.udiv(rhs))
}

/// Evaluate `comb.divs`: Signed two's-complement division.
///
/// Returns `Err(EvalError::DivisionByZero)` if divisor is zero, preserving undefined behavior.
/// The overflow case `MIN / -1` wraps to `MIN`, as in SystemVerilog.
pub fn eval_divs(lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "divs")?;
    if rhs.is_zero() {
        return Err(EvalError::DivisionByZero);
    }
    Ok(lhs.sdiv(rhs))
}

/// Evaluate `comb.modu`: Unsigned remainder.
///
/// Returns `Err(EvalError::RemainderByZero)` if divisor is zero, preserving undefined behavior.
pub fn eval_modu(lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "modu")?;
    if rhs.is_zero() {
        return Err(EvalError::RemainderByZero);
    }
    Ok(lhs.urem(rhs))
}

/// Evaluate `comb.mods`: Signed two's-complement remainder.
///
/// Returns `Err(EvalError::RemainderByZero)` if divisor is zero, preserving undefined behavior.
pub fn eval_mods(lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "mods")?;
    if rhs.is_zero() {
        return Err(EvalError::RemainderByZero);
    }
    Ok(lhs.srem(rhs))
}

/// Evaluate `comb.shl`: Logical shift left.
///
/// Shift amounts $\ge W$ produce zero.
pub fn eval_shl(val: &APInt, shift: &APInt) -> Result<APInt, EvalError> {
    same_width(val, shift, "shl")?;
    match shift_amount(val, shift)? {
        Some(_) => Ok(val.shl(shift)),
        None => Ok(APInt::zero(width(val.bw())?)),
    }
}

/// Evaluate `comb.shru`: Logical shift right.
///
/// Shift amounts $\ge W$ produce zero.
pub fn eval_shru(val: &APInt, shift: &APInt) -> Result<APInt, EvalError> {
    same_width(val, shift, "shru")?;
    match shift_amount(val, shift)? {
        Some(_) => Ok(val.lshr(shift)),
        None => Ok(APInt::zero(width(val.bw())?)),
    }
}

/// Evaluate `comb.shrs`: Arithmetic shift right.
///
/// Shift amounts $\ge W$ fill with the sign bit.
pub fn eval_shrs(val: &APInt, shift: &APInt) -> Result<APInt, EvalError> {
    same_width(val, shift, "shrs")?;
    let w = width(val.bw())?;
    match shift_amount(val, shift)? {
        Some(_) => Ok(val.ashr(shift)),
        None if val.slt(&APInt::zero(w)) => Ok(APInt::umax(w)),
        None => Ok(APInt::zero(w)),
    }
}

/// Evaluate `comb.and`: Bitwise AND across non-empty operands.
pub fn eval_and(inputs: &[&APInt]) -> Result<APInt, EvalError> {
    fold_bitwise(inputs, "and", |a, b| a.and(b))
}

/// Evaluate `comb.or`: Bitwise OR across non-empty operands.
pub fn eval_or(inputs: &[&APInt]) -> Result<APInt, EvalError> {
    fold_bitwise(inputs, "or", |a, b| a.or(b))
}

/// Evaluate `comb.xor`: Bitwise XOR across non-empty operands.
pub fn eval_xor(inputs: &[&APInt]) -> Result<APInt, EvalError> {
    fold_bitwise(inputs, "xor", |a, b| a.xor(b))
}

/// Evaluate `comb.not`: Bitwise inversion `~val`.
pub fn eval_not(val: &APInt) -> Result<APInt, EvalError> {
    Ok(val.xor(&APInt::umax(width(val.bw())?)))
}

/// Evaluate `comb.neg`: Two's-complement negation `-val = 0 - val`.
pub fn eval_neg(val: &APInt) -> Result<APInt, EvalError> {
    Ok(APInt::zero(width(val.bw())?).sub(val))
}

/// Evaluate `comb.any`: OR reduction. Returns 1-bit `1` if any bit is set, else `0`.
pub fn eval_any(val: &APInt) -> APInt {
    one_bit(!val.is_zero())
}

/// Evaluate `comb.all`: AND reduction. Returns 1-bit `1` if all bits are set, else `0`.
pub fn eval_all(val: &APInt) -> Result<APInt, EvalError> {
    Ok(one_bit(*val == APInt::umax(width(val.bw())?)))
}

/// Evaluate `comb.parity`: Parity reduction (XOR of all bits).
/// Returns 1-bit `1` if the number of set bits is odd, else `0`.
pub fn eval_parity(val: &APInt) -> APInt {
    // `to_u8_slice` zeroes bits beyond the width, so whole bytes can be counted.
    let mut bytes = vec![0u8; val.bw().div_ceil(8)];
    val.to_u8_slice(&mut bytes);
    let odd = bytes.iter().fold(0u32, |acc, b| acc ^ (b.count_ones() & 1));
    one_bit(odd == 1)
}

/// Evaluate `comb.icmp`: Integer comparison according to predicate.
pub fn eval_icmp(pred: ICmpPredicate, lhs: &APInt, rhs: &APInt) -> Result<APInt, EvalError> {
    same_width(lhs, rhs, "icmp")?;
    let b = match pred {
        ICmpPredicate::EQ => lhs == rhs,
        ICmpPredicate::NE => lhs != rhs,
        ICmpPredicate::SLT => lhs.slt(rhs),
        ICmpPredicate::SLE => lhs.sle(rhs),
        ICmpPredicate::SGT => lhs.sgt(rhs),
        ICmpPredicate::SGE => lhs.sge(rhs),
        ICmpPredicate::ULT => lhs.ult(rhs),
        ICmpPredicate::ULE => lhs.ule(rhs),
        ICmpPredicate::UGT => lhs.ugt(rhs),
        ICmpPredicate::UGE => lhs.uge(rhs),
    };
    Ok(one_bit(b))
}

/// Evaluate `comb.mux`: 2-to-1 Multiplexer.
pub fn eval_mux(cond: &APInt, true_val: &APInt, false_val: &APInt) -> Result<APInt, EvalError> {
    if cond.bw() != 1 {
        return Err(EvalError::BitWidthMismatch(
            "mux condition must be 1-bit".into(),
        ));
    }
    same_width(true_val, false_val, "mux branch")?;
    if !cond.is_zero() {
        Ok(true_val.clone())
    } else {
        Ok(false_val.clone())
    }
}

/// Evaluate `comb.concat`: Concatenates operands from high bits to low bits.
///
/// Input `[v_hi, v_lo]` yields a word where `v_hi` occupies the MSBs and `v_lo` the LSBs.
pub fn eval_concat(inputs: &[&APInt]) -> Result<APInt, EvalError> {
    if inputs.is_empty() {
        return Err(EvalError::EmptyOperands);
    }
    let total = inputs
        .iter()
        .try_fold(0usize, |acc, x| acc.checked_add(x.bw()))
        .ok_or_else(|| EvalError::OutOfBounds("concat width overflows usize".into()))?;
    let total = width(total)?;
    // Walk from the last (lowest) operand up, tracking its bit offset.
    let mut result = APInt::zero(total);
    let mut offset = 0usize;
    for opd in inputs.iter().rev() {
        result = result.or(&place(opd, offset, total));
        offset = offset
            .checked_add(opd.bw())
            .ok_or_else(|| EvalError::OutOfBounds("concat offset overflows usize".into()))?;
    }
    Ok(result)
}

/// Evaluate `comb.extract`: Extract a bit slice `[low_bit + width - 1 : low_bit]`.
pub fn eval_extract(val: &APInt, low_bit: usize, res_width: usize) -> Result<APInt, EvalError> {
    let res_w = width(res_width)?;
    let in_range = low_bit
        .checked_add(res_width)
        .is_some_and(|end| end <= val.bw());
    if !in_range {
        return Err(EvalError::OutOfBounds(format!(
            "low_bit ({}) + width ({}) exceeds input width ({})",
            low_bit,
            res_width,
            val.bw()
        )));
    }
    let in_w = width(val.bw())?;
    // In range implies `low_bit < bw`, so the amount fits in `bw` bits.
    Ok(val.lshr(&APInt::from_usize(low_bit, in_w)).zext(res_w))
}

/// Evaluate `comb.replicate`: Replicate input `count` times.
pub fn eval_replicate(val: &APInt, count: usize) -> Result<APInt, EvalError> {
    let total = val
        .bw()
        .checked_mul(count)
        .ok_or_else(|| EvalError::OutOfBounds("replicate width overflows usize".into()))?;
    let total = width(total)?;
    let mut result = APInt::zero(total);
    let mut offset = 0usize;
    for _ in 0..count {
        result = result.or(&place(val, offset, total));
        offset = offset
            .checked_add(val.bw())
            .ok_or_else(|| EvalError::OutOfBounds("replicate offset overflows usize".into()))?;
    }
    Ok(result)
}

// -----------------------------------------------------------------------------
// Constant Folder for comb Operations
// -----------------------------------------------------------------------------

/// Attempt to retrieve the constant `APInt` value of an SSA value, if produced by `hw.constant`.
pub fn get_constant_value(ctx: &Context, val: Value) -> Option<APInt> {
    let def_op = val.defining_op()?;
    let const_op = Operation::get_op::<ConstantOp>(def_op, ctx)?;
    Some(const_op.get_attr_value(ctx)?.value().clone())
}

fn unary<'a>(values: &[&'a APInt], op: &str) -> Result<&'a APInt, EvalError> {
    match values {
        [a] => Ok(a),
        _ => Err(EvalError::OperandCount(format!(
            "{op} expects 1 operand, found {}",
            values.len()
        ))),
    }
}

fn binary<'a>(values: &[&'a APInt], op: &str) -> Result<(&'a APInt, &'a APInt), EvalError> {
    match values {
        [a, b] => Ok((a, b)),
        _ => Err(EvalError::OperandCount(format!(
            "{op} expects 2 operands, found {}",
            values.len()
        ))),
    }
}

/// Read an integer attribute as a `usize`, rejecting values that do not fit.
fn attr_usize(ctx: &Context, attr: &IntegerAttr, what: &str) -> Result<usize, EvalError> {
    attr_u64(ctx, attr)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| EvalError::OutOfBounds(format!("{what} does not fit in a usize")))
}

/// Treat division and remainder by zero as "do not fold".
fn undefined_is_none(r: Result<APInt, EvalError>) -> Result<Option<APInt>, EvalError> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(EvalError::DivisionByZero | EvalError::RemainderByZero) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The function a `comb` op computes, with its attributes read out.
///
/// This is the one place that maps an op to its evaluator. The constant
/// folder decodes and applies in one step. A simulator decodes each op once
/// and applies it on every cycle, without the [`Context`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombFn {
    Add,
    Sub,
    Mul,
    DivU,
    DivS,
    ModU,
    ModS,
    Shl,
    ShrU,
    ShrS,
    And,
    Or,
    Xor,
    Not,
    Neg,
    Any,
    All,
    Parity,
    Mux,
    ICmp(ICmpPredicate),
    Concat,
    Extract { low_bit: usize, width: usize },
    Replicate { count: usize },
}

impl CombFn {
    /// Read the function of `op_ptr`, which must be a `comb` op.
    pub fn decode(ctx: &Context, op_ptr: Ptr<Operation>) -> Result<Self, EvalError> {
        let name = Operation::get_opid(op_ptr, ctx).to_string();
        Ok(match name.as_str() {
            "comb.add" => Self::Add,
            "comb.sub" => Self::Sub,
            "comb.mul" => Self::Mul,
            "comb.divu" => Self::DivU,
            "comb.divs" => Self::DivS,
            "comb.modu" => Self::ModU,
            "comb.mods" => Self::ModS,
            "comb.shl" => Self::Shl,
            "comb.shru" => Self::ShrU,
            "comb.shrs" => Self::ShrS,
            "comb.and" => Self::And,
            "comb.or" => Self::Or,
            "comb.xor" => Self::Xor,
            "comb.not" => Self::Not,
            "comb.neg" => Self::Neg,
            "comb.any" => Self::Any,
            "comb.all" => Self::All,
            "comb.parity" => Self::Parity,
            "comb.mux" => Self::Mux,
            "comb.concat" => Self::Concat,
            "comb.icmp" => {
                let icmp_op = Operation::get_op::<ICmpOp>(op_ptr, ctx)
                    .ok_or_else(|| EvalError::UnsupportedOperation(name.clone()))?;
                Self::ICmp(
                    icmp_op
                        .predicate(ctx)
                        .map_err(|e| EvalError::MissingAttribute(e.to_string()))?,
                )
            }
            "comb.extract" => {
                let ext_op = Operation::get_op::<ExtractOp>(op_ptr, ctx)
                    .ok_or_else(|| EvalError::UnsupportedOperation(name.clone()))?;
                let low_attr = ext_op
                    .low_bit(ctx)
                    .map_err(|e| EvalError::MissingAttribute(e.to_string()))?;
                let res_ty = ext_op.result(ctx).get_type(ctx);
                let width = res_ty
                    .deref(ctx)
                    .downcast_ref::<IntegerType>()
                    .map(|t| t.width() as usize)
                    .ok_or_else(|| {
                        EvalError::BitWidthMismatch("extract result must be an integer".into())
                    })?;
                Self::Extract {
                    low_bit: attr_usize(ctx, &low_attr, "extract low_bit")?,
                    width,
                }
            }
            "comb.replicate" => {
                let rep_op = Operation::get_op::<ReplicateOp>(op_ptr, ctx)
                    .ok_or_else(|| EvalError::UnsupportedOperation(name.clone()))?;
                let count_attr = rep_op
                    .count(ctx)
                    .map_err(|e| EvalError::MissingAttribute(e.to_string()))?;
                Self::Replicate {
                    count: attr_usize(ctx, &count_attr, "replicate count")?,
                }
            }
            _ => {
                return Err(EvalError::UnsupportedOperation(format!(
                    "{name} is not a comb operation with an evaluator"
                )));
            }
        })
    }

    /// Apply the function to operand values, in operand order.
    ///
    /// Division and remainder by zero are undefined and return an error.
    pub fn apply(self, v: &[&APInt]) -> Result<APInt, EvalError> {
        match self {
            Self::Add => binary(v, "add").and_then(|(a, b)| eval_add(a, b)),
            Self::Sub => binary(v, "sub").and_then(|(a, b)| eval_sub(a, b)),
            Self::Mul => binary(v, "mul").and_then(|(a, b)| eval_mul(a, b)),
            Self::DivU => binary(v, "divu").and_then(|(a, b)| eval_divu(a, b)),
            Self::DivS => binary(v, "divs").and_then(|(a, b)| eval_divs(a, b)),
            Self::ModU => binary(v, "modu").and_then(|(a, b)| eval_modu(a, b)),
            Self::ModS => binary(v, "mods").and_then(|(a, b)| eval_mods(a, b)),
            Self::Shl => binary(v, "shl").and_then(|(a, b)| eval_shl(a, b)),
            Self::ShrU => binary(v, "shru").and_then(|(a, b)| eval_shru(a, b)),
            Self::ShrS => binary(v, "shrs").and_then(|(a, b)| eval_shrs(a, b)),
            Self::And => eval_and(v),
            Self::Or => eval_or(v),
            Self::Xor => eval_xor(v),
            Self::Not => eval_not(unary(v, "not")?),
            Self::Neg => eval_neg(unary(v, "neg")?),
            Self::Any => Ok(eval_any(unary(v, "any")?)),
            Self::All => eval_all(unary(v, "all")?),
            Self::Parity => Ok(eval_parity(unary(v, "parity")?)),
            Self::Mux => match v {
                [c, t, f] => eval_mux(c, t, f),
                _ => Err(EvalError::OperandCount(format!(
                    "mux expects 3 operands, found {}",
                    v.len()
                ))),
            },
            Self::ICmp(pred) => binary(v, "icmp").and_then(|(a, b)| eval_icmp(pred, a, b)),
            Self::Concat => eval_concat(v),
            Self::Extract { low_bit, width } => eval_extract(unary(v, "extract")?, low_bit, width),
            Self::Replicate { count } => eval_replicate(unary(v, "replicate")?, count),
        }
    }
}

/// Attempt to constant fold a `comb` operation if all of its operands are known constants.
///
/// Returns `Ok(Some(result_apint))` if folded successfully.
/// Returns `Ok(None)` if the operation has non-constant inputs or division/remainder by zero (undefined).
pub fn fold_comb_op(ctx: &Context, op_ptr: Ptr<Operation>) -> Result<Option<APInt>, EvalError> {
    // All comb ops require constant operands to fold
    let operands: Vec<Value> = op_ptr.deref(ctx).operands().collect();
    let mut v = Vec::with_capacity(operands.len());
    for opd in operands {
        match get_constant_value(ctx, opd) {
            Some(c) => v.push(c),
            None => return Ok(None),
        }
    }
    let refs: Vec<&APInt> = v.iter().collect();
    undefined_is_none(CombFn::decode(ctx, op_ptr)?.apply(&refs))
}
