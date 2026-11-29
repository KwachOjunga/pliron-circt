//! Module-level hardware legality checks that cannot be expressed by one op.

use std::collections::{HashMap, HashSet};

use pliron::{
    builtin::{attributes::StringAttr, op_interfaces::SymbolOpInterface},
    context::{Context, Ptr},
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    location::Located,
    op::{Op, verify_op},
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
    verify_err,
};

use crate::attr_utils::required_attr;

use crate::{
    hw::ops::{ExternModuleOp, InstanceOp, ModuleOp, Ports, module_ports, verify_instance_ports},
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
/// Equivalent to [`validate_design`] with no external modules.
pub fn validate_modules(ctx: &Context, modules: &[ModuleOp]) -> Result<()> {
    validate_design(ctx, modules, &[])
}

/// Validate a whole design: modules with bodies plus external declarations.
///
/// On top of [`validate_module`] for each module, this checks what no single
/// module can see:
/// - every module and extern symbol is defined once;
/// - every `hw.instance` names a module or extern in the design, and its
///   operands and results match that callee's ports;
/// - every `sv.instance` names a module or extern in the design;
/// - no module instantiates itself, directly or through other modules.
pub fn validate_design(
    ctx: &Context,
    modules: &[ModuleOp],
    externs: &[ExternModuleOp],
) -> Result<()> {
    // Symbol name -> (op, ports, index into `modules` if it has a body).
    let mut table: HashMap<Identifier, (Ptr<Operation>, Ports, Option<usize>)> = HashMap::new();
    for (index, module) in modules.iter().enumerate() {
        define(
            ctx,
            &mut table,
            module.get_operation(),
            module.get_symbol_name(ctx),
            Some(index),
        )?;
    }
    for ext in externs {
        verify_op(ext, ctx)?;
        define(
            ctx,
            &mut table,
            ext.get_operation(),
            ext.get_symbol_name(ctx),
            None,
        )?;
    }

    // callees[i] = indices of the modules (with bodies) that module i instantiates.
    let mut callees: Vec<Vec<usize>> = vec![Vec::new(); modules.len()];
    for (index, module) in modules.iter().enumerate() {
        validate_module(ctx, module)?;
        for op_ptr in module.get_body(ctx).deref(ctx).iter(ctx) {
            if let Some(instance) = Operation::get_op::<InstanceOp>(op_ptr, ctx) {
                let name: Identifier = instance.module_name(ctx)?.into();
                let Some((_, ports, callee)) = table.get(&name) else {
                    return verify_err!(
                        op_ptr.deref(ctx).loc(),
                        "unresolved hw.instance module reference @{}",
                        name
                    );
                };
                verify_instance_ports(&op_ptr.deref(ctx), ctx, ports)?;
                if let (Some(callee), Some(edges)) = (callee, callees.get_mut(index)) {
                    edges.push(*callee);
                }
            }

            if let Some(instance) = Operation::get_op::<SvInstanceOp>(op_ptr, ctx) {
                let name = required_attr(
                    &instance,
                    ctx,
                    instance.get_attr_sv_instance_module(ctx),
                    "sv_instance_module",
                )?;
                if !table.keys().any(|symbol| symbol.as_ref() == name.as_ref()) {
                    return verify_err!(
                        op_ptr.deref(ctx).loc(),
                        "unresolved sv.instance module reference"
                    );
                }
            }
        }
    }

    if let Some(cycle) = find_instance_cycle(&callees) {
        let names: Vec<String> = cycle
            .iter()
            .filter_map(|&i| modules.get(i))
            .map(|m| format!("@{}", m.get_symbol_name(ctx)))
            .collect();
        let loc = cycle
            .first()
            .and_then(|&i| modules.get(i))
            .map(|m| m.loc(ctx))
            .unwrap_or(pliron::location::Location::Unknown);
        return verify_err!(
            loc,
            "recursive module instantiation: {}",
            names.join(" -> ")
        );
    }
    Ok(())
}

/// Record a module or extern in the design's symbol table.
fn define(
    ctx: &Context,
    table: &mut HashMap<Identifier, (Ptr<Operation>, Ports, Option<usize>)>,
    op: Ptr<Operation>,
    name: Identifier,
    index: Option<usize>,
) -> Result<()> {
    let ports = match module_ports(ctx, op) {
        Some(ports) => ports?,
        None => return verify_err!(op.deref(ctx).loc(), "not an hw.module or hw.module_extern"),
    };
    if table.contains_key(&name) {
        return verify_err!(
            op.deref(ctx).loc(),
            "module symbol @{} is defined more than once",
            name
        );
    }
    table.insert(name, (op, ports, index));
    Ok(())
}

/// Find a cycle in the instance graph, returned as the modules on it with the
/// first repeated at the end. Iterative depth-first search, so deep
/// hierarchies cannot overflow the stack.
fn find_instance_cycle(callees: &[Vec<usize>]) -> Option<Vec<usize>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        OnPath,
        Done,
    }
    let mut mark = vec![Mark::New; callees.len()];
    for root in 0..callees.len() {
        if mark.get(root) != Some(&Mark::New) {
            continue;
        }
        // Stack of (module, index of the next callee to visit).
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        if let Some(m) = mark.get_mut(root) {
            *m = Mark::OnPath;
        }
        while let Some(&mut (node, ref mut next)) = stack.last_mut() {
            let Some(&callee) = callees.get(node).and_then(|c| c.get(*next)) else {
                if let Some(m) = mark.get_mut(node) {
                    *m = Mark::Done;
                }
                stack.pop();
                continue;
            };
            *next = next.saturating_add(1);
            match mark.get(callee) {
                Some(Mark::OnPath) => {
                    let start = stack.iter().position(|&(n, _)| n == callee).unwrap_or(0);
                    let mut cycle: Vec<usize> = stack
                        .get(start..)
                        .unwrap_or(&[])
                        .iter()
                        .map(|&(n, _)| n)
                        .collect();
                    cycle.push(callee);
                    return Some(cycle);
                }
                Some(Mark::New) => {
                    if let Some(m) = mark.get_mut(callee) {
                        *m = Mark::OnPath;
                    }
                    stack.push((callee, 0));
                }
                _ => {}
            }
        }
    }
    None
}
