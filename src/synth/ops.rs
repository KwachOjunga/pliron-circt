//! Operations defined in the `synth` dialect.

use core::num::NonZero;

use pliron::{
    attribute::AttrObj,
    builtin::{
        attributes::{BoolAttr, VecAttr},
        op_interfaces::{NRegionsInterface, OneResultInterface},
    },
    common_traits::Verify,
    context::Context,
    derive::{op_interface_impl, pliron_op},
    op::Op,
    operation::Operation,
    opts::dce::SideEffects,
    result::Result,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
    value::Value,
    verify_err,
};

use crate::{
    attr_utils::required,
    comb::{EvalError, utils::verify_variadic_bitwise},
    type_class::verify_all_data,
};

/// An operand of an AIG node and whether it is inverted.
pub type Literal = (Value, bool);

/// An AND whose inputs can each be inverted: `synth.and_inv`.
///
/// ```text
/// result = (inv_0 ? ~x_0 : x_0) & ... & (inv_{n-1} ? ~x_{n-1} : x_{n-1})
/// ```
///
/// applied bitwise, for n >= 1 operands of one type `iN`. With one operand it
/// is a buffer or an inverter; there is no separate NOT node. It is pure and
/// has zero latency.
///
/// The `inverted` attribute is semantic. It holds one `builtin.bool` per
/// operand.
#[pliron_op(
    name = "synth.and_inv",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface],
    attributes = (inverted: VecAttr),
)]
pub struct AndInvOp;

impl Verify for AndInvOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        // First, so that a clock or reset is reported as such, not as a
        // non-integer. Gating a clock is `seq.clock_gate`, not logic.
        verify_all_data(&op, ctx, "synth.and_inv")?;
        verify_variadic_bitwise(&op, ctx, "synth.and_inv")?;
        self.inverted(ctx).map(|_| ())
    }
}

#[op_interface_impl]
impl SideEffects for AndInvOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

impl AndInvOp {
    /// Create an AND of `literals`, whose values all have type `ty`.
    pub fn new(ctx: &mut Context, literals: &[Literal], ty: TypeHandle) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![ty],
            literals.iter().map(|(v, _)| *v).collect(),
            vec![],
            0,
        );
        let and = AndInvOp { op };
        and.set_inverted(ctx, literals.iter().map(|(_, inv)| *inv));
        and
    }

    /// Create an inverter: an AND of the one literal `~x`.
    pub fn inverter(ctx: &mut Context, x: Value) -> Self {
        let ty = x.get_type(ctx);
        Self::new(ctx, &[(x, true)], ty)
    }

    pub(super) fn set_inverted(&self, ctx: &Context, flags: impl Iterator<Item = bool>) {
        let flags = flags.map(|f| Box::new(BoolAttr::new(f)) as AttrObj);
        self.set_attr_inverted(ctx, VecAttr::new(flags.collect()));
    }

    /// Get the result value.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }

    /// The inversion flags, one per operand. Fails if the attribute is
    /// missing or malformed, or has the wrong length.
    pub fn inverted(&self, ctx: &Context) -> Result<Vec<bool>> {
        let attr = required(
            self.get_attr_inverted(ctx),
            self.loc(ctx),
            "synth.and_inv",
            "inverted",
        )?;
        let mut flags = Vec::with_capacity(attr.0.len());
        for a in &attr.0 {
            let Some(flag) = a.downcast_ref::<BoolAttr>() else {
                return verify_err!(
                    self.loc(ctx),
                    "synth.and_inv inverted must hold only booleans"
                );
            };
            flags.push(bool::from(flag.clone()));
        }
        let operands = self.get_operation().deref(ctx).get_num_operands();
        if flags.len() != operands {
            return verify_err!(
                self.loc(ctx),
                "synth.and_inv has {} operands but {} inverted flags",
                operands,
                flags.len()
            );
        }
        Ok(flags)
    }

    /// The operands with their inversion flags.
    pub fn literals(&self, ctx: &Context) -> Result<Vec<Literal>> {
        let flags = self.inverted(ctx)?;
        let op = self.get_operation().deref(ctx);
        Ok(op.operands().zip(flags).collect())
    }
}

/// `v`, or `~v` if `inverted`.
pub(super) fn literal_value(v: &APInt, inverted: bool) -> core::result::Result<APInt, EvalError> {
    let w = NonZero::new(v.bw()).ok_or(EvalError::ZeroWidth)?;
    Ok(if inverted {
        v.xor(&APInt::umax(w))
    } else {
        v.clone()
    })
}

/// Evaluate `synth.and_inv` on operand values and their inversion flags.
pub fn eval_and_inv(inputs: &[(&APInt, bool)]) -> core::result::Result<APInt, EvalError> {
    let ((first, inverted), rest) = inputs.split_first().ok_or(EvalError::EmptyOperands)?;
    let mut acc = literal_value(first, *inverted)?;
    for (v, inverted) in rest {
        if v.bw() != acc.bw() {
            return Err(EvalError::BitWidthMismatch(
                "and_inv operands must have equal width".into(),
            ));
        }
        acc = acc.and(&literal_value(v, *inverted)?);
    }
    Ok(acc)
}

/// Register all `synth` operations in [Context].
pub fn register(ctx: &mut Context) {
    AndInvOp::register(ctx);
}
