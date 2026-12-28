//! The forms a module can be in on its way to technology mapping
//! (`docs/synth_dialect.md`, "Canonical forms").
//!
//! A form is a property of a module that a pass requires or establishes. It
//! is not a verifier rule: a module in no form at all is still valid IR.

use pliron::{
    basic_block::BasicBlock,
    builtin::types::{IntegerType, Signedness},
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::verify_op,
    operation::Operation,
    printable::Printable,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err,
};

use super::ops::AndInvOp;
use crate::{
    comb::{ConcatOp, ExtractOp, ReplicateOp},
    hw::{ConstantOp, InstanceOp, ModuleOp, OutputOp},
    seq::{ClockGateOp, ClockType, CompRegOp, FirRegOp, FromResetOp, ResetType, ToResetOp},
};

/// A form of a module. Each form includes the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Form {
    /// Only `synth.and_inv`, constants, bit routing (`comb.concat`,
    /// `comb.extract`, `comb.replicate`), registers with constant reset
    /// values, clock gates, conversions between resets and `i1`, instances and `hw.output`,
    /// on integers, clocks and resets.
    Synth,
    /// Every `synth.and_inv` is on `i1`. Words exist only at ports,
    /// registers and instances: `comb.extract` reads one of those, and
    /// `comb.concat` feeds only those. There is no `comb.replicate`.
    BitBlasted,
    /// Every `synth.and_inv` has one or two operands.
    StrictAig,
}

/// Fail unless `module` verifies and is in `form`. The error names the first
/// op that is not allowed.
pub fn check_form(ctx: &Context, module: &ModuleOp, form: Form) -> Result<()> {
    check_form_with(ctx, module, form, &|_| false)
}

/// Like [`check_form`], but any op for which `is_known` holds is allowed too, as if it were
/// an instance. The caller must know what it does.
pub(crate) fn check_form_with(
    ctx: &Context,
    module: &ModuleOp,
    form: Form,
    is_known: &dyn Fn(Ptr<Operation>) -> bool,
) -> Result<()> {
    verify_op(module, ctx)?;
    check_ops(ctx, module.get_body(ctx), form, is_known)
}

/// Fail unless `body`, which must verify, is in `form`.
pub(super) fn check_block(ctx: &Context, body: Ptr<BasicBlock>, form: Form) -> Result<()> {
    check_ops(ctx, body, form, &|_| false)
}

fn check_ops(
    ctx: &Context,
    body: Ptr<BasicBlock>,
    form: Form,
    is_known: &dyn Fn(Ptr<Operation>) -> bool,
) -> Result<()> {
    for op in body.deref(ctx).iter(ctx) {
        if is_known(op) {
            continue;
        }
        check_synth(ctx, op)?;
        if form >= Form::BitBlasted {
            check_bit_blasted(ctx, body, op)?;
        }
        if form >= Form::StrictAig {
            check_strict(ctx, op)?;
        }
    }
    for arg in body.deref(ctx).arguments() {
        if !is_allowed_type(ctx, arg.get_type(ctx)) {
            return verify_err!(
                body.deref(ctx).loc(),
                "synth form allows only integer, clock and reset ports, found {}",
                arg.get_type(ctx).disp(ctx)
            );
        }
    }
    Ok(())
}

/// Whether `module` verifies and is in [`Form::Synth`].
pub fn is_synth_form(ctx: &Context, module: &ModuleOp) -> bool {
    check_form(ctx, module, Form::Synth).is_ok()
}

/// Whether `module` verifies and is in [`Form::BitBlasted`].
pub fn is_bit_blasted(ctx: &Context, module: &ModuleOp) -> bool {
    check_form(ctx, module, Form::BitBlasted).is_ok()
}

/// Whether `module` verifies and is in [`Form::StrictAig`], the input
/// contract of technology mapping and AIGER export.
pub fn is_strict_aig(ctx: &Context, module: &ModuleOp) -> bool {
    check_form(ctx, module, Form::StrictAig).is_ok()
}

/// Whether values of type `ty` can occur in [`Form::Synth`].
pub(crate) fn is_allowed_type(ctx: &Context, ty: TypeHandle) -> bool {
    let ty = ty.deref(ctx);
    ty.downcast_ref::<IntegerType>()
        .is_some_and(|t| t.signedness() == Signedness::Signless && t.width() > 0)
        || ty.downcast_ref::<ClockType>().is_some()
        || ty.downcast_ref::<ResetType>().is_some()
}

fn check_synth(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    let is_register = is_register(ctx, op);
    let allowed = is_register
        || Operation::is_op::<AndInvOp>(op, ctx)
        || Operation::is_op::<ConstantOp>(op, ctx)
        || Operation::is_op::<ConcatOp>(op, ctx)
        || Operation::is_op::<ExtractOp>(op, ctx)
        || Operation::is_op::<ReplicateOp>(op, ctx)
        || Operation::is_op::<FromResetOp>(op, ctx)
        || Operation::is_op::<ToResetOp>(op, ctx)
        || Operation::is_op::<ClockGateOp>(op, ctx)
        || Operation::is_op::<InstanceOp>(op, ctx)
        || Operation::is_op::<OutputOp>(op, ctx);
    let name = Operation::get_opid(op, ctx);
    let op_ref = op.deref(ctx);
    if !allowed {
        return verify_err!(
            op_ref.loc(),
            "{} is not allowed in synth form; it must be lowered first",
            name
        );
    }
    for ty in op_ref.results().map(|r| r.get_type(ctx)) {
        if !is_allowed_type(ctx, ty) {
            return verify_err!(
                op_ref.loc(),
                "synth form allows only integer, clock and reset values, but {} has type {}",
                name,
                ty.disp(ctx)
            );
        }
    }
    if let Some(reg) = Operation::get_op::<FirRegOp>(op, ctx) {
        let constant = reg
            .reset_value(ctx)
            .defining_op()
            .is_some_and(|def| Operation::is_op::<ConstantOp>(def, ctx));
        if !constant {
            return verify_err!(
                op_ref.loc(),
                "synth form requires the reset value of seq.firreg to be an hw.constant"
            );
        }
    }
    Ok(())
}

pub(super) fn is_register(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<CompRegOp>(op, ctx) || Operation::is_op::<FirRegOp>(op, ctx)
}

/// Whether `v` is where a word may come from: a port, a register or an
/// instance.
pub(super) fn is_word_source(ctx: &Context, body: Ptr<BasicBlock>, v: Value) -> bool {
    match v.defining_op() {
        Some(def) => is_register(ctx, def) || Operation::is_op::<InstanceOp>(def, ctx),
        None => v.defining_block() == Some(body),
    }
}

/// Fail unless `op` in `body` uses words only as [`Form::BitBlasted`] allows.
pub(crate) fn check_bit_blasted(
    ctx: &Context,
    body: Ptr<BasicBlock>,
    op: Ptr<Operation>,
) -> Result<()> {
    let op_ref = op.deref(ctx);
    if let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) {
        let ty = node.result(ctx).get_type(ctx);
        let one_bit = ty
            .deref(ctx)
            .downcast_ref::<IntegerType>()
            .is_some_and(|t| t.width() == 1);
        if !one_bit {
            return verify_err!(
                op_ref.loc(),
                "bit-blasted form requires synth.and_inv on i1, found {}",
                ty.disp(ctx)
            );
        }
    } else if Operation::is_op::<ReplicateOp>(op, ctx) {
        return verify_err!(
            op_ref.loc(),
            "comb.replicate is not allowed in bit-blasted form"
        );
    } else if let Some(extract) = Operation::get_op::<ExtractOp>(op, ctx) {
        if !is_word_source(ctx, body, extract.val(ctx)) {
            return verify_err!(
                op_ref.loc(),
                "in bit-blasted form, comb.extract must read a port, a register or an instance"
            );
        }
    } else if let Some(concat) = Operation::get_op::<ConcatOp>(op, ctx) {
        for r#use in concat.result(ctx).uses(ctx) {
            let user = r#use.user_op();
            let sink = is_register(ctx, user)
                || Operation::is_op::<InstanceOp>(user, ctx)
                || Operation::is_op::<OutputOp>(user, ctx);
            if !sink {
                return verify_err!(
                    op_ref.loc(),
                    "in bit-blasted form, comb.concat must feed a port, a register or an \
                     instance, but it feeds {}",
                    Operation::get_opid(user, ctx)
                );
            }
        }
    }
    Ok(())
}

fn check_strict(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    let op_ref = op.deref(ctx);
    let operands = op_ref.get_num_operands();
    if Operation::is_op::<AndInvOp>(op, ctx) && operands > 2 {
        return verify_err!(
            op_ref.loc(),
            "a strict AIG allows at most two operands on synth.and_inv, found {}",
            operands
        );
    }
    Ok(())
}
