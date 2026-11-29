//! Shared helpers for reading attributes without panicking.

use core::{num::NonZero, ops::Deref};

use pliron::{
    builtin::{attributes::IntegerAttr, types::Signedness},
    context::Context,
    location::Location,
    op::Op,
    result::Result,
    utils::apint::APInt,
    verify_error,
};

/// Clone a required attribute out of an op, or report which op lacks it.
///
/// Op accessors use this instead of `expect`. An attribute that the verifier
/// requires can still be missing in IR that has not been verified yet, and
/// that case must surface as a diagnostic, not as a panic.
pub(crate) fn required<T: Clone, R: Deref<Target = T>>(
    attr: Option<R>,
    loc: Location,
    op_name: &str,
    attr_name: &str,
) -> Result<T> {
    attr.map(|a| a.deref().clone())
        .ok_or_else(|| verify_error!(loc, "{op_name} requires attribute '{attr_name}'"))
}

/// Read an integer attribute as a `u64`, or `None` if its value does not fit.
///
/// `APInt::to_u64` keeps only the low 64 bits, so a 128-bit `2^64 + 1` would
/// read as `1`. A negative value of a signed attribute type is also rejected,
/// so `-1 : si64` cannot turn into `u64::MAX`.
pub(crate) fn attr_u64(ctx: &Context, attr: &IntegerAttr) -> Option<u64> {
    let value = attr.value();
    let w = NonZero::new(value.bw())?;
    let signed = attr.get_type().deref(ctx).signedness() == Signedness::Signed;
    if signed && value.slt(&APInt::zero(w)) {
        return None;
    }
    if value.bw() > 64 && value.ugt(&APInt::from_u64(u64::MAX, w)) {
        return None;
    }
    Some(value.to_u64())
}

/// [`required`] for an op accessor, naming the op from its `OpId`.
pub(crate) fn required_attr<T: Clone, R: Deref<Target = T>>(
    op: &impl Op,
    ctx: &Context,
    attr: Option<R>,
    attr_name: &str,
) -> Result<T> {
    required(attr, op.loc(ctx), &op.get_opid().to_string(), attr_name)
}
