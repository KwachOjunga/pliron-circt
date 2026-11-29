//! Typed lowering helpers from semantic hardware dialects into `sv` intent.

use pliron::{
    builtin::attributes::StringAttr,
    common_traits::{Named, Verify},
    context::Context,
    linked_list::ContainsLinkedList,
    location::Located,
    op::{Op, verify_op},
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err,
};
use std::collections::HashMap;

use crate::{
    hw::ops::{ModuleOp, OutputOp},
    seq::ops::{CompRegOp, FirRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp},
    sv::ops::{AlwaysFfNoResetOp, AlwaysFfOp, AssignOp, MemDeclOp, MemReadOp, MemWriteOp},
};

enum RegisterPlan {
    Plain {
        clock: Value,
        input: Value,
        target: String,
    },
    Reset {
        clock: Value,
        input: Value,
        reset: Value,
        reset_value: Value,
        target: String,
        is_async_reset: bool,
        reset_polarity: String,
    },
}

enum MemoryPlan {
    Read {
        clock: Value,
        memory: Value,
        address: Value,
        data_ty: TypeHandle,
        target: String,
    },
    Write {
        clock: Value,
        memory: Value,
        address: Value,
        data: Value,
        enable: Value,
        target: String,
    },
}

fn result_target(ctx: &Context, value: Value, ordinal: usize) -> String {
    value
        .given_name(ctx)
        .map(|name| name.to_string())
        .unwrap_or_else(|| format!("state_{}", ordinal))
}

/// Lower a verified combinational value to a named continuous assignment.
pub fn lower_assign(ctx: &mut Context, target: impl Into<StringAttr>, value: Value) -> AssignOp {
    AssignOp::new(ctx, target, value)
}

/// Lower a plain `seq.compreg` to reset-free `sv.always_ff` intent.
pub fn lower_compreg(
    ctx: &mut Context,
    source: &CompRegOp,
    target: impl Into<StringAttr>,
) -> AlwaysFfNoResetOp {
    AlwaysFfNoResetOp::new(ctx, target, source.clock(ctx), source.input(ctx))
}

/// Lower a verified reset-bearing register to reset-aware `sv.always_ff` intent.
pub fn lower_firreg(
    ctx: &mut Context,
    source: &FirRegOp,
    target: impl Into<StringAttr>,
) -> Result<AlwaysFfOp> {
    let is_async_reset = source.is_async_reset(ctx)?;
    let reset_polarity = source.reset_polarity(ctx)?;
    Ok(AlwaysFfOp::new(
        ctx,
        target,
        source.clock(ctx),
        source.input(ctx),
        source.reset(ctx),
        source.reset_value(ctx),
        is_async_reset,
        reset_polarity,
    ))
}

/// Lower a synchronous memory read while preserving its one-cycle latency.
pub fn lower_mem_read(
    ctx: &mut Context,
    source: &HLMemReadOp,
    target: impl Into<StringAttr>,
) -> MemReadOp {
    MemReadOp::new(
        ctx,
        target,
        source.clock(ctx),
        source.memory(ctx),
        source.address(ctx),
        source.result(ctx).get_type(ctx),
    )
}

/// Lower a synchronous memory write while preserving its enable and edge.
pub fn lower_mem_write(
    ctx: &mut Context,
    source: &HLMemWriteOp,
    target: impl Into<StringAttr>,
) -> MemWriteOp {
    MemWriteOp::new(
        ctx,
        target,
        source.clock(ctx),
        source.memory(ctx),
        source.address(ctx),
        source.data(ctx),
        source.enable(ctx),
    )
}

/// Convert all supported sequential operations in a module to SV operations.
///
/// The source operations remain in the module so later passes can compare the
/// semantic IR with its emission intent. Generated operations are inserted
/// immediately before `hw.output`, preserving the module terminator rule.
/// Unsupported operations are left untouched and are reported by the returned
/// conversion count only through the operations that were converted.
pub fn lower_module_registers(ctx: &mut Context, module: &ModuleOp) -> Result<usize> {
    verify_op(module, ctx)?;
    let body = module.get_body(ctx);
    let output = match body
        .deref(ctx)
        .iter(ctx)
        .find(|op| Operation::is_op::<OutputOp>(*op, ctx))
    {
        Some(output) => output,
        None => {
            return verify_err!(
                module.loc(ctx),
                "SV lowering requires an hw.output terminator"
            );
        }
    };
    let mut plans = Vec::new();
    let mut ordinal = 0;
    for op_ptr in body.deref(ctx).iter(ctx) {
        if let Some(compreg) = Operation::get_op::<CompRegOp>(op_ptr, ctx) {
            compreg.verify(ctx)?;
            plans.push(RegisterPlan::Plain {
                clock: compreg.clock(ctx),
                input: compreg.input(ctx),
                target: result_target(ctx, compreg.result(ctx), ordinal),
            });
            ordinal = ordinal.saturating_add(1);
        } else if let Some(firreg) = Operation::get_op::<FirRegOp>(op_ptr, ctx) {
            firreg.verify(ctx)?;
            plans.push(RegisterPlan::Reset {
                clock: firreg.clock(ctx),
                input: firreg.input(ctx),
                reset: firreg.reset(ctx),
                reset_value: firreg.reset_value(ctx),
                target: result_target(ctx, firreg.result(ctx), ordinal),
                is_async_reset: firreg.is_async_reset(ctx)?,
                reset_polarity: firreg.reset_polarity(ctx)?.as_ref().to_owned(),
            });
            ordinal = ordinal.saturating_add(1);
        }
    }

    let converted = plans.len();
    for plan in plans {
        match plan {
            RegisterPlan::Plain {
                clock,
                input,
                target,
            } => {
                let lowered = AlwaysFfNoResetOp::new(ctx, target, clock, input);
                lowered.get_operation().insert_before(ctx, output);
            }
            RegisterPlan::Reset {
                clock,
                input,
                reset,
                reset_value,
                target,
                is_async_reset,
                reset_polarity,
            } => {
                let lowered = AlwaysFfOp::new(
                    ctx,
                    target,
                    clock,
                    input,
                    reset,
                    reset_value,
                    is_async_reset,
                    reset_polarity,
                );
                lowered.get_operation().insert_before(ctx, output);
            }
        }
    }
    Ok(converted)
}

/// Fail unless every memory port reads or writes a `seq.hlmem` declared in
/// this module. The verifier already guarantees this for verified IR; it is
/// repeated here so that lowering fails before changing anything, instead of
/// half-way through.
fn check_memory_sources(ctx: &Context, module: &ModuleOp) -> Result<()> {
    for op_ptr in module.get_body(ctx).deref(ctx).iter(ctx) {
        let memory = if let Some(read) = Operation::get_op::<HLMemReadOp>(op_ptr, ctx) {
            read.memory(ctx)
        } else if let Some(write) = Operation::get_op::<HLMemWriteOp>(op_ptr, ctx) {
            write.memory(ctx)
        } else {
            continue;
        };
        let declared = memory
            .defining_op()
            .is_some_and(|def| Operation::is_op::<HLMemOp>(def, ctx));
        if !declared {
            return verify_err!(
                op_ptr.deref(ctx).loc(),
                "SV lowering requires a declared source memory"
            );
        }
    }
    Ok(())
}

/// Lower all supported sequential register and memory port operations.
///
/// Lowering is all-or-nothing: every check runs before the module is
/// changed, so an error leaves it exactly as it was (audit H11).
pub fn lower_module(ctx: &mut Context, module: &ModuleOp) -> Result<usize> {
    verify_op(module, ctx)?;
    check_memory_sources(ctx, module)?;
    let registers = lower_module_registers(ctx, module)?;
    let body = module.get_body(ctx);
    let output = match body
        .deref(ctx)
        .iter(ctx)
        .find(|op| Operation::is_op::<OutputOp>(*op, ctx))
    {
        Some(output) => output,
        None => {
            return verify_err!(
                module.loc(ctx),
                "SV lowering requires an hw.output terminator"
            );
        }
    };
    let mut memory_values = HashMap::new();
    let mut memory_sources = Vec::new();
    let mut memory_ordinal: usize = 0;
    for op_ptr in body.deref(ctx).iter(ctx) {
        if let Some(memory) = Operation::get_op::<HLMemOp>(op_ptr, ctx) {
            memory.verify(ctx)?;
            let source_value = memory.result(ctx);
            let target = source_value
                .given_name(ctx)
                .map(|name| name.to_string())
                .unwrap_or_else(|| format!("memory_{}", memory_ordinal));
            memory_ordinal = memory_ordinal.saturating_add(1);
            memory_sources.push((source_value, target, source_value.get_type(ctx)));
        }
    }
    for (source_value, target, memory_type) in memory_sources {
        let lowered = MemDeclOp::new(ctx, target, memory_type);
        memory_values.insert(source_value, lowered.result(ctx));
        lowered.get_operation().insert_before(ctx, output);
    }
    let mut plans = Vec::new();
    let mut ordinal: usize = 0;
    for op_ptr in body.deref(ctx).iter(ctx) {
        if let Some(read) = Operation::get_op::<HLMemReadOp>(op_ptr, ctx) {
            read.verify(ctx)?;
            let Some(memory) = memory_values.get(&read.memory(ctx)).copied() else {
                return verify_err!(
                    read.loc(ctx),
                    "SV lowering requires a declared source memory"
                );
            };
            plans.push(MemoryPlan::Read {
                clock: read.clock(ctx),
                memory,
                address: read.address(ctx),
                data_ty: read.result(ctx).get_type(ctx),
                target: format!("read_data_{}", ordinal),
            });
            ordinal = ordinal.saturating_add(1);
        } else if let Some(write) = Operation::get_op::<HLMemWriteOp>(op_ptr, ctx) {
            write.verify(ctx)?;
            let Some(memory) = memory_values.get(&write.memory(ctx)).copied() else {
                return verify_err!(
                    write.loc(ctx),
                    "SV lowering requires a declared source memory"
                );
            };
            plans.push(MemoryPlan::Write {
                clock: write.clock(ctx),
                memory,
                address: write.address(ctx),
                data: write.data(ctx),
                enable: write.enable(ctx),
                target: format!("write_mem_{}", ordinal),
            });
            ordinal = ordinal.saturating_add(1);
        }
    }
    let memory_count = plans.len();
    for plan in plans {
        let lowered = match plan {
            MemoryPlan::Read {
                clock,
                memory,
                address,
                data_ty,
                target,
            } => MemReadOp::new(ctx, target, clock, memory, address, data_ty).get_operation(),
            MemoryPlan::Write {
                clock,
                memory,
                address,
                data,
                enable,
                target,
            } => MemWriteOp::new(ctx, target, clock, memory, address, data, enable).get_operation(),
        };
        lowered.insert_before(ctx, output);
    }
    Ok(registers.saturating_add(memory_count))
}
