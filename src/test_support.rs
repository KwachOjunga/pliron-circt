//! Shared IR-building helpers for in-crate unit tests.
//!
//! Integration tests under `tests/` cannot see private modules such as
//! `comb::eval` or `comb::canonicalization`, so those modules are tested from
//! inside the crate with these helpers.

#![allow(unused)]
use core::num::NonZero;

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    op::Op,
    r#type::TypeHandle,
    utils::apint::APInt,
    value::Value,
};

use crate::hw::{ConstantOp, ModuleOp, ModuleType};

/// A fresh context with every dialect registered.
pub(crate) fn context() -> Context {
    let mut ctx = Context::new();
    crate::register_all(&mut ctx);
    ctx
}

/// Signless integer type of `width` bits.
pub(crate) fn int_ty(ctx: &Context, width: u32) -> TypeHandle {
    IntegerType::get(ctx, width, Signedness::Signless).into()
}

/// `APInt` of `width` bits holding `value` (truncated to the width).
pub(crate) fn apint(width: usize, value: u128) -> APInt {
    APInt::from_u128(value, NonZero::new(width).expect("non-zero width"))
}

/// Create an `hw.module` whose body block has one argument per input type.
pub(crate) fn module(
    ctx: &mut Context,
    name: &str,
    inputs: Vec<TypeHandle>,
) -> (ModuleOp, Ptr<BasicBlock>) {
    let names: Vec<String> = (0..inputs.len()).map(|i| format!("in{i}")).collect();
    let ports: Vec<(&str, TypeHandle)> = names.iter().map(String::as_str).zip(inputs).collect();
    let signature = ModuleType::from_ports(ctx, &ports, &[]).expect("valid port names");
    let module = ModuleOp::new(ctx, name.try_into().expect("valid identifier"), signature);
    let body = module.get_body(ctx);
    (module, body)
}

/// Block argument `index` of `body`.
pub(crate) fn arg(ctx: &Context, body: Ptr<BasicBlock>, index: usize) -> Value {
    body.deref(ctx).get_argument(index)
}

/// Append `hw.constant value : i<width>` to `body` and return its result.
pub(crate) fn constant(ctx: &mut Context, body: Ptr<BasicBlock>, width: u32, value: u128) -> Value {
    let ty = IntegerType::get(ctx, width, Signedness::Signless);
    let op = ConstantOp::new(ctx, IntegerAttr::new(ty, apint(width as usize, value)));
    op.get_operation().insert_at_back(body, ctx);
    op.result(ctx)
}
