//! Module-level hardware legality checks that cannot be expressed by one op.

use std::collections::HashSet;

use pliron::{
    builtin::{attributes::StringAttr, op_interfaces::SymbolOpInterface},
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::verify_op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
    verify_err,
};

use crate::attr_utils::required_attr;

use crate::{
    hw::ops::{InstanceOp, ModuleOp},
    seq::types::{ClockType, MemoryType, ResetType},
    sv::{
        AlwaysCombOp, AlwaysFfNoResetOp, AlwaysFfOp, AssignOp, InstanceOp as SvInstanceOp,
        LogicDeclOp, MemDeclOp, MemReadOp, MemWriteOp,
    },
};

/// Validate module-wide invariants after local operation verification.
///
/// This pass checks identity and cross-operation relationships that individual
/// operation verifiers cannot see: emitted target uniqueness, instance naming,
/// clock/reset assignment boundaries, and same-address memory write conflicts.
/// It intentionally does not resolve symbols across a module collection; that
/// requires a symbol-table pass over all top-level modules.
pub fn validate_module(ctx: &Context, module: &ModuleOp) -> Result<()> {
    // Verify the module *and every nested op* first, so the checks below can
    // rely on each op's local contract (audit finding H3).
    verify_op(module, ctx)?;

    let body = module.get_body(ctx);
    let mut target_names = HashSet::new();
    let mut instance_names = HashSet::new();
    let mut memory_writes: Vec<(Value, Value)> = Vec::new();
    let clock_ty = ClockType::get(ctx).into();
    let reset_ty = ResetType::get(ctx).into();

    for op_ptr in body.deref(ctx).iter(ctx) {
        let loc = op_ptr.deref(ctx).loc();

        if let Some(assign) = Operation::get_op::<AssignOp>(op_ptr, ctx) {
            claim_target(&mut target_names, &assign.target(ctx)?, loc.clone())?;
            let result_type = assign.result(ctx).get_type(ctx);
            if result_type == clock_ty || result_type == reset_ty {
                return verify_err!(
                    loc,
                    "sv.assign cannot emit a clock or reset value as ordinary data"
                );
            }
        }

        if let Some(target) = unique_target(ctx, op_ptr)? {
            claim_target(&mut target_names, &target, loc.clone())?;
        }

        if let Some(write) = Operation::get_op::<MemWriteOp>(op_ptr, ctx) {
            let target = required_attr(
                &write,
                ctx,
                write.get_attr_memory_write_target(ctx),
                "memory_write_target",
            )?;
            target_names.insert(target.as_ref().to_owned());
        }

        if let Some(instance) = Operation::get_op::<InstanceOp>(op_ptr, ctx) {
            let instance_name = instance.instance_name(ctx)?;
            if instance_name.as_ref().is_empty() {
                return verify_err!(loc, "hw.instance name must not be empty");
            }
            if !instance_names.insert(instance_name.as_ref().to_owned()) {
                return verify_err!(
                    loc,
                    "duplicate hw.instance name '{}' in module",
                    instance_name.as_ref()
                );
            }
            if instance.module_name(ctx)?.as_ref().as_ref().is_empty() {
                return verify_err!(loc, "hw.instance module reference must not be empty");
            }
        }

        if let Some(instance) = Operation::get_op::<SvInstanceOp>(op_ptr, ctx) {
            let instance_name = required_attr(
                &instance,
                ctx,
                instance.get_attr_sv_instance_name(ctx),
                "sv_instance_name",
            )?;
            if !instance_names.insert(instance_name.as_ref().to_owned()) {
                return verify_err!(
                    loc,
                    "duplicate instance name '{}' in module",
                    instance_name.as_ref()
                );
            }
        }

        if Operation::is_op::<crate::seq::ops::HLMemWriteOp>(op_ptr, ctx) {
            let op = op_ptr.deref(ctx);
            let memory_type = op.get_operand(1).get_type(ctx);
            if memory_type
                .deref(ctx)
                .downcast_ref::<MemoryType>()
                .is_some()
            {
                let pair = (op.get_operand(1), op.get_operand(2));
                if memory_writes.contains(&pair) {
                    return verify_err!(
                        loc,
                        "conflicting writes to the same memory and address in one module"
                    );
                }
                memory_writes.push(pair);
            }
        }
    }

    Ok(())
}

/// Record `target` as emitted, failing if another op already emits it.
fn claim_target(
    names: &mut HashSet<String>,
    target: &StringAttr,
    loc: pliron::location::Location,
) -> Result<()> {
    if names.insert(target.as_ref().to_owned()) {
        Ok(())
    } else {
        verify_err!(
            loc,
            "duplicate SV target name '{}' in module",
            target.as_ref()
        )
    }
}

/// The target name of an op whose emitted name must be unique in the module.
fn unique_target(ctx: &Context, op_ptr: Ptr<Operation>) -> Result<Option<StringAttr>> {
    if let Some(op) = Operation::get_op::<AlwaysCombOp>(op_ptr, ctx) {
        return required_attr(&op, ctx, op.get_attr_comb_target(ctx), "comb_target").map(Some);
    }
    if let Some(op) = Operation::get_op::<LogicDeclOp>(op_ptr, ctx) {
        return required_attr(&op, ctx, op.get_attr_logic_target(ctx), "logic_target").map(Some);
    }
    if let Some(op) = Operation::get_op::<MemDeclOp>(op_ptr, ctx) {
        return required_attr(&op, ctx, op.get_attr_memory_target(ctx), "memory_target").map(Some);
    }
    if let Some(op) = Operation::get_op::<MemReadOp>(op_ptr, ctx) {
        return required_attr(
            &op,
            ctx,
            op.get_attr_memory_read_target(ctx),
            "memory_read_target",
        )
        .map(Some);
    }
    if let Some(op) = Operation::get_op::<AlwaysFfOp>(op_ptr, ctx) {
        return required_attr(&op, ctx, op.get_attr_ff_target(ctx), "ff_target").map(Some);
    }
    if let Some(op) = Operation::get_op::<AlwaysFfNoResetOp>(op_ptr, ctx) {
        return required_attr(&op, ctx, op.get_attr_ff_nr_target(ctx), "ff_nr_target").map(Some);
    }
    Ok(None)
}

/// Validate a collection of modules and resolve every local instance target.
///
/// This is intentionally separate from `validate_module`: a single module
/// cannot prove that an instance's referenced symbol exists elsewhere.
pub fn validate_modules(ctx: &Context, modules: &[ModuleOp]) -> Result<()> {
    let symbols: HashSet<_> = modules
        .iter()
        .map(|module| module.get_symbol_name(ctx))
        .collect();
    for module in modules {
        validate_module(ctx, module)?;
        for op_ptr in module.get_body(ctx).deref(ctx).iter(ctx) {
            if let Some(instance) = Operation::get_op::<InstanceOp>(op_ptr, ctx)
                && !symbols.contains(&instance.module_name(ctx)?.into())
            {
                return verify_err!(
                    op_ptr.deref(ctx).loc(),
                    "unresolved hw.instance module reference"
                );
            }

            if let Some(instance) = Operation::get_op::<SvInstanceOp>(op_ptr, ctx) {
                let name = required_attr(
                    &instance,
                    ctx,
                    instance.get_attr_sv_instance_module(ctx),
                    "sv_instance_module",
                )?;
                if !symbols
                    .iter()
                    .any(|symbol| symbol.as_ref() == name.as_ref())
                {
                    return verify_err!(
                        op_ptr.deref(ctx).loc(),
                        "unresolved sv.instance module reference"
                    );
                }
            }
        }
    }
    Ok(())
}
