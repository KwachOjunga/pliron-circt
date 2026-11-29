use pliron::{
    context::Context, location::Located, operation::Operation, result::Result, r#type::Typed,
    verify_err,
};

use crate::comb::types::{verify_i1, verify_integer_type};

// -----------------------------------------------------------------------------
// Common Verification Helpers
// -----------------------------------------------------------------------------

pub fn verify_binary_arithmetic(op: &Operation, ctx: &Context, op_name: &str) -> Result<()> {
    let lhs_w = verify_integer_type(
        op,
        ctx,
        op.get_operand(0).get_type(ctx),
        &format!("{} lhs", op_name),
    )?;
    let rhs_w = verify_integer_type(
        op,
        ctx,
        op.get_operand(1).get_type(ctx),
        &format!("{} rhs", op_name),
    )?;
    if lhs_w != rhs_w {
        return verify_err!(
            op.loc(),
            "{} operand width mismatch: lhs has width {}, rhs has width {}",
            op_name,
            lhs_w,
            rhs_w
        );
    }
    let res_w = verify_integer_type(
        op,
        ctx,
        op.get_result(0).get_type(ctx),
        &format!("{} result", op_name),
    )?;
    if res_w != lhs_w {
        return verify_err!(
            op.loc(),
            "{} result width mismatch: expected width {}, found {}",
            op_name,
            lhs_w,
            res_w
        );
    }
    Ok(())
}

pub fn verify_unary(op: &Operation, ctx: &Context, op_name: &str) -> Result<()> {
    let in_w = verify_integer_type(
        op,
        ctx,
        op.get_operand(0).get_type(ctx),
        &format!("{} input", op_name),
    )?;
    let res_w = verify_integer_type(
        op,
        ctx,
        op.get_result(0).get_type(ctx),
        &format!("{} result", op_name),
    )?;
    if res_w != in_w {
        return verify_err!(
            op.loc(),
            "{} result width mismatch: expected width {}, found {}",
            op_name,
            in_w,
            res_w
        );
    }
    Ok(())
}

pub fn verify_reduction(op: &Operation, ctx: &Context, op_name: &str) -> Result<()> {
    let _in_w = verify_integer_type(
        op,
        ctx,
        op.get_operand(0).get_type(ctx),
        &format!("{} input", op_name),
    )?;
    verify_i1(
        op,
        ctx,
        op.get_result(0).get_type(ctx),
        &format!("{} result", op_name),
    )
}

pub fn verify_variadic_bitwise(op: &Operation, ctx: &Context, op_name: &str) -> Result<()> {
    if op.get_num_operands() == 0 {
        return verify_err!(
            op.loc(),
            "{} requires at least one operand, found 0",
            op_name
        );
    }
    let first_w = verify_integer_type(
        op,
        ctx,
        op.get_operand(0).get_type(ctx),
        &format!("{} operand 0", op_name),
    )?;
    for i in 1..op.get_num_operands() {
        let opd_w = verify_integer_type(
            op,
            ctx,
            op.get_operand(i).get_type(ctx),
            &format!("{} operand {}", op_name, i),
        )?;
        if opd_w != first_w {
            return verify_err!(
                op.loc(),
                "{} operand width mismatch: operand 0 has width {}, operand {} has width {}",
                op_name,
                first_w,
                i,
                opd_w
            );
        }
    }
    let res_w = verify_integer_type(
        op,
        ctx,
        op.get_result(0).get_type(ctx),
        &format!("{} result", op_name),
    )?;
    if res_w != first_w {
        return verify_err!(
            op.loc(),
            "{} result width mismatch: expected width {}, found {}",
            op_name,
            first_w,
            res_w
        );
    }
    Ok(())
}
