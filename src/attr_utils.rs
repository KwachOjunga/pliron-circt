//! Shared helpers for reading attributes without panicking.

use core::ops::Deref;

use pliron::{location::Location, result::Result, verify_error};

#[cfg(feature = "hw")]
use core::num::NonZero;
#[cfg(feature = "hw")]
use pliron::{
    builtin::{attributes::IntegerAttr, types::Signedness},
    context::Context,
    utils::apint::APInt,
};
#[cfg(feature = "seq")]
use pliron::{context::Context as OpContext, op::Op};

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
#[cfg(feature = "hw")]
pub(crate) fn attr_u64(ctx: &Context, attr: &IntegerAttr) -> Option<u64> {
    let value = attr.value();
    let w = NonZero::new(value.bw())?;
    let signed = attr.get_type().deref(ctx).signedness() == Signedness::Signed;
    if signed && value.slt(&APInt::zero(w)) {
        return None;
    }
    // For widths of 64 bits or less, `from_u64` truncates `u64::MAX` to
    // all-ones, so nothing compares greater and every value fits.
    if value.ugt(&APInt::from_u64(u64::MAX, w)) {
        return None;
    }
    Some(value.to_u64())
}

/// [`required`] for an op accessor, naming the op from its `OpId`.
#[cfg(feature = "seq")]
pub(crate) fn required_attr<T: Clone, R: Deref<Target = T>>(
    op: &impl Op,
    ctx: &OpContext,
    attr: Option<R>,
    attr_name: &str,
) -> Result<T> {
    required(attr, op.loc(ctx), &op.get_opid().to_string(), attr_name)
}
