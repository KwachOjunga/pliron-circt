//! Deterministic SystemVerilog emission for the implemented `sv` operations.

use pliron::{
    builtin::{attributes::IntegerAttr, op_interfaces::SymbolOpInterface, types::IntegerType},
    common_traits::Named,
    context::Context,
    linked_list::ContainsLinkedList,
    location::Located,
    op::{Op, verify_op},
    operation::Operation,
    printable::Printable,
    result::Result,
    r#type::Typed,
    value::Value,
    verify_err, verify_error,
};

use crate::{
    attr_utils::{attr_u64, required_attr},
    hw::ops::ModuleOp,
    seq::{
        ops::{CompRegOp, FirRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp},
        types::{ClockType, MemoryType, ResetType},
    },
    sv::ops::{
        AlwaysCombOp, AlwaysFfNoResetOp, AlwaysFfOp, AssignOp, BinaryExprOp, BpaOp, CaseOp,
        ConcatExprOp, ConstantExprOp, IndexExprOp, InstanceOp, LogicDeclOp, MemDeclOp, MemReadOp,
        MemWriteOp, MuxExprOp, NbaOp, RegDeclOp, SliceExprOp, UnaryExprOp, WireDeclOp,
    },
};

fn value_name(ctx: &Context, value: Value) -> String {
    value
        .given_name(ctx)
        .map(|name| name.to_string())
        .unwrap_or_else(|| value.unique_name(ctx).to_string())
}

/// Read an emission attribute as a `u64`, or report it.
fn attr_value(ctx: &Context, attr: &IntegerAttr, what: &str) -> Result<u64> {
    attr_u64(ctx, attr).ok_or_else(|| {
        verify_error!(
            pliron::location::Location::Unknown,
            "SV printer: {what} does not fit in 64 bits"
        )
    })
}

/// `[width-1:0]` for a vector, or the empty string for a single bit.
fn packed_range(width: u32) -> Result<String> {
    match width {
        0 => verify_err!(
            pliron::location::Location::Unknown,
            "SV printer: zero-width integer types cannot be emitted"
        ),
        1 => Ok(String::new()),
        w => Ok(format!(" [{}:0]", w.saturating_sub(1))),
    }
}

fn render_expr(ctx: &Context, value: Value) -> Result<String> {
    if let Some(defining_op) = value.defining_op() {
        if let Some(bin) = Operation::get_op::<BinaryExprOp>(defining_op, ctx) {
            return Ok(format!(
                "{} {} {}",
                render_expr(ctx, bin.lhs(ctx))?,
                bin.operator(ctx)?.as_ref(),
                render_expr(ctx, bin.rhs(ctx))?
            ));
        }
        if let Some(un) = Operation::get_op::<UnaryExprOp>(defining_op, ctx) {
            return Ok(format!(
                "{}{}",
                un.operator(ctx)?.as_ref(),
                render_expr(ctx, un.val(ctx))?
            ));
        }
        if let Some(constant) = Operation::get_op::<ConstantExprOp>(defining_op, ctx) {
            let val = attr_value(ctx, &constant.value(ctx)?, "sv.constant value")?;
            let width = attr_value(ctx, &constant.width(ctx)?, "sv.constant width")?;
            if width == 32 || width == 0 {
                return Ok(format!("{}", val));
            } else {
                return Ok(format!("{}'d{}", width, val));
            }
        }
        if let Some(mux) = Operation::get_op::<MuxExprOp>(defining_op, ctx) {
            return Ok(format!(
                "{} ? {} : {}",
                render_expr(ctx, mux.cond(ctx))?,
                render_expr(ctx, mux.true_val(ctx))?,
                render_expr(ctx, mux.false_val(ctx))?
            ));
        }
        if let Some(concat) = Operation::get_op::<ConcatExprOp>(defining_op, ctx) {
            let in_strs = concat
                .inputs(ctx)
                .into_iter()
                .map(|v| render_expr(ctx, v))
                .collect::<Result<Vec<String>>>()?;
            return Ok(format!("{{{}}}", in_strs.join(", ")));
        }
        if let Some(slice) = Operation::get_op::<SliceExprOp>(defining_op, ctx) {
            let low = attr_value(ctx, &slice.low_bit(ctx)?, "sv.slice_expr low bit")?;
            let width = attr_value(ctx, &slice.width(ctx)?, "sv.slice_expr width")?;
            let base = render_expr(ctx, slice.val(ctx))?;
            if width == 1 {
                return Ok(format!("{}[{}]", base, low));
            }
            let Some(high) = low.checked_add(width).and_then(|end| end.checked_sub(1)) else {
                return verify_err!(
                    slice.loc(ctx),
                    "sv.slice_expr bounds overflow: low bit {} + width {}",
                    low,
                    width
                );
            };
            return Ok(format!("{}[{}:{}]", base, high, low));
        }
        if let Some(idx) = Operation::get_op::<IndexExprOp>(defining_op, ctx) {
            return Ok(format!(
                "{}[{}]",
                render_expr(ctx, idx.val(ctx))?,
                render_expr(ctx, idx.index(ctx))?
            ));
        }
    }
    Ok(value_name(ctx, value))
}

fn sv_type_handle(ctx: &Context, ty: pliron::r#type::TypeHandle) -> Result<String> {
    let type_ref = ty.deref(ctx);
    if let Some(integer) = type_ref.downcast_ref::<IntegerType>() {
        Ok(format!("logic{}", packed_range(integer.width())?))
    } else if type_ref.downcast_ref::<ClockType>().is_some()
        || type_ref.downcast_ref::<ResetType>().is_some()
    {
        Ok("logic".to_string())
    } else {
        Ok(ty.disp(ctx).to_string())
    }
}

fn sv_type(ctx: &Context, value: Value) -> Result<String> {
    sv_type_handle(ctx, value.get_type(ctx))
}

fn sv_decl_type(ctx: &Context, value: Value, kind: &str) -> Result<String> {
    let ty = value.get_type(ctx);
    if let Some(integer) = ty.deref(ctx).downcast_ref::<IntegerType>() {
        Ok(format!("{}{}", kind, packed_range(integer.width())?))
    } else {
        Ok(format!("{} {}", kind, sv_type(ctx, value)?))
    }
}

fn memory_name(ctx: &Context, value: Value) -> Result<String> {
    if let Some(defining_op) = value.defining_op()
        && let Some(memory) = Operation::get_op::<MemDeclOp>(defining_op, ctx)
    {
        let target = required_attr(
            &memory,
            ctx,
            memory.get_attr_memory_target(ctx),
            "memory_target",
        )?;
        return Ok(target.as_ref().to_owned());
    }
    Ok(value_name(ctx, value))
}

fn operand(ctx: &Context, op_ptr: pliron::context::Ptr<Operation>, index: usize) -> Value {
    op_ptr.deref(ctx).get_operand(index)
}

fn render_op(ctx: &Context, op_ptr: pliron::context::Ptr<Operation>) -> Result<Option<String>> {
    if let Some(comb) = Operation::get_op::<AlwaysCombOp>(op_ptr, ctx) {
        let target = required_attr(&comb, ctx, comb.get_attr_comb_target(ctx), "comb_target")?;
        return Ok(Some(format!(
            "always_comb begin\n  {} = {};\nend",
            target.as_ref(),
            render_expr(ctx, operand(ctx, op_ptr, 0))?
        )));
    }
    if let Some(instance) = Operation::get_op::<InstanceOp>(op_ptr, ctx) {
        let operands: Vec<Value> = op_ptr.deref(ctx).operands().collect();
        let inputs = operands
            .into_iter()
            .map(|v| render_expr(ctx, v))
            .collect::<Result<Vec<String>>>()?
            .join(", ");
        let module = required_attr(
            &instance,
            ctx,
            instance.get_attr_sv_instance_module(ctx),
            "sv_instance_module",
        )?;
        let name = required_attr(
            &instance,
            ctx,
            instance.get_attr_sv_instance_name(ctx),
            "sv_instance_name",
        )?;
        return Ok(Some(format!(
            "{} {} ({});",
            module.as_ref(),
            name.as_ref(),
            inputs
        )));
    }
    if let Some(assign) = Operation::get_op::<AssignOp>(op_ptr, ctx) {
        return Ok(Some(format!(
            "assign {} = {};",
            assign.target(ctx)?.as_ref(),
            render_expr(ctx, operand(ctx, op_ptr, 0))?
        )));
    }
    if let Some(bpa) = Operation::get_op::<BpaOp>(op_ptr, ctx) {
        return Ok(Some(format!(
            "{} = {};",
            bpa.target(ctx)?.as_ref(),
            render_expr(ctx, bpa.value(ctx))?
        )));
    }
    if let Some(nba) = Operation::get_op::<NbaOp>(op_ptr, ctx) {
        return Ok(Some(format!(
            "{} <= {};",
            nba.target(ctx)?.as_ref(),
            render_expr(ctx, nba.value(ctx))?
        )));
    }
    if let Some(declaration) = Operation::get_op::<LogicDeclOp>(op_ptr, ctx) {
        let target = required_attr(
            &declaration,
            ctx,
            declaration.get_attr_logic_target(ctx),
            "logic_target",
        )?;
        return Ok(Some(format!(
            "{} {};",
            sv_decl_type(ctx, declaration.result(ctx), "logic")?,
            target.as_ref()
        )));
    }
    if let Some(declaration) = Operation::get_op::<WireDeclOp>(op_ptr, ctx) {
        return Ok(Some(format!(
            "{} {};",
            sv_decl_type(ctx, declaration.result(ctx), "wire")?,
            declaration.target(ctx)?.as_ref()
        )));
    }
    if let Some(declaration) = Operation::get_op::<RegDeclOp>(op_ptr, ctx) {
        return Ok(Some(format!(
            "{} {};",
            sv_decl_type(ctx, declaration.result(ctx), "reg")?,
            declaration.target(ctx)?.as_ref()
        )));
    }
    if let Some(memory) = Operation::get_op::<MemDeclOp>(op_ptr, ctx) {
        let memory_type = op_ptr.deref(ctx).get_result(0).get_type(ctx);
        let memory_type_ref = memory_type.deref(ctx);
        let Some(memory_type) = memory_type_ref.downcast_ref::<MemoryType>() else {
            return verify_err!(
                memory.loc(ctx),
                "sv.mem_decl result must have !seq.mem type"
            );
        };
        let Some(last) = memory_type.depth().checked_sub(1) else {
            return verify_err!(memory.loc(ctx), "sv.mem_decl memory depth must be positive");
        };
        let element = sv_type_handle(ctx, memory_type.element_type())?;
        let target = required_attr(
            &memory,
            ctx,
            memory.get_attr_memory_target(ctx),
            "memory_target",
        )?;
        return Ok(Some(format!(
            "{} {} [0:{}];",
            element,
            target.as_ref(),
            last
        )));
    }
    if let Some(read) = Operation::get_op::<MemReadOp>(op_ptr, ctx) {
        let target = required_attr(
            &read,
            ctx,
            read.get_attr_memory_read_target(ctx),
            "memory_read_target",
        )?;
        return Ok(Some(format!(
            "always_ff @(posedge {}) begin\n  {} <= {}[{}];\nend",
            value_name(ctx, operand(ctx, op_ptr, 0)),
            target.as_ref(),
            memory_name(ctx, operand(ctx, op_ptr, 1))?,
            render_expr(ctx, operand(ctx, op_ptr, 2))?
        )));
    }
    if Operation::is_op::<MemWriteOp>(op_ptr, ctx) {
        return Ok(Some(format!(
            "always_ff @(posedge {}) begin\n  if ({})\n    {}[{}] <= {};\nend",
            value_name(ctx, operand(ctx, op_ptr, 0)),
            render_expr(ctx, operand(ctx, op_ptr, 4))?,
            memory_name(ctx, operand(ctx, op_ptr, 1))?,
            render_expr(ctx, operand(ctx, op_ptr, 2))?,
            render_expr(ctx, operand(ctx, op_ptr, 3))?
        )));
    }
    if let Some(always) = Operation::get_op::<AlwaysFfNoResetOp>(op_ptr, ctx) {
        let target = required_attr(
            &always,
            ctx,
            always.get_attr_ff_nr_target(ctx),
            "ff_nr_target",
        )?;
        return Ok(Some(format!(
            "always_ff @(posedge {}) begin\n  {} <= {};\nend",
            value_name(ctx, operand(ctx, op_ptr, 0)),
            target.as_ref(),
            render_expr(ctx, operand(ctx, op_ptr, 1))?
        )));
    }
    if let Some(always) = Operation::get_op::<AlwaysFfOp>(op_ptr, ctx) {
        let polarity = required_attr(
            &always,
            ctx,
            always.get_attr_ff_reset_polarity(ctx),
            "ff_reset_polarity",
        )?;
        let async_reset = bool::from(required_attr(
            &always,
            ctx,
            always.get_attr_ff_async_reset(ctx),
            "ff_async_reset",
        )?);
        let target = required_attr(&always, ctx, always.get_attr_ff_target(ctx), "ff_target")?;
        let clock_name = value_name(ctx, operand(ctx, op_ptr, 0));
        let reset_name = value_name(ctx, operand(ctx, op_ptr, 2));
        let active_high = polarity.as_ref() == "active_high";
        let reset_event = if active_high {
            format!("posedge {}", reset_name)
        } else {
            format!("negedge {}", reset_name)
        };
        let event = if async_reset {
            format!("posedge {} or {}", clock_name, reset_event)
        } else {
            format!("posedge {}", clock_name)
        };
        let condition = if active_high {
            reset_name
        } else {
            format!("!{}", reset_name)
        };
        return Ok(Some(format!(
            "always_ff @({}) begin\n  if ({})\n    {} <= {};\n  else\n    {} <= {};\nend",
            event,
            condition,
            target.as_ref(),
            render_expr(ctx, operand(ctx, op_ptr, 3))?,
            target.as_ref(),
            render_expr(ctx, operand(ctx, op_ptr, 1))?
        )));
    }
    Ok(None)
}

/// The declaration a name-introducing op contributes: `(target, value, kind)`.
fn declaration(
    ctx: &Context,
    op_ptr: pliron::context::Ptr<Operation>,
) -> Result<Option<(String, Value, &'static str)>> {
    let owned = |attr: pliron::builtin::attributes::StringAttr| attr.as_ref().to_string();
    if let Some(decl) = Operation::get_op::<LogicDeclOp>(op_ptr, ctx) {
        let target = required_attr(&decl, ctx, decl.get_attr_logic_target(ctx), "logic_target")?;
        return Ok(Some((owned(target), decl.result(ctx), "logic")));
    }
    if let Some(decl) = Operation::get_op::<WireDeclOp>(op_ptr, ctx) {
        return Ok(Some((owned(decl.target(ctx)?), decl.result(ctx), "wire")));
    }
    if let Some(decl) = Operation::get_op::<RegDeclOp>(op_ptr, ctx) {
        return Ok(Some((owned(decl.target(ctx)?), decl.result(ctx), "reg")));
    }
    if let Some(assign) = Operation::get_op::<AssignOp>(op_ptr, ctx) {
        return Ok(Some((
            owned(assign.target(ctx)?),
            operand(ctx, op_ptr, 0),
            "wire",
        )));
    }
    if let Some(always) = Operation::get_op::<AlwaysFfOp>(op_ptr, ctx) {
        let target = required_attr(&always, ctx, always.get_attr_ff_target(ctx), "ff_target")?;
        return Ok(Some((owned(target), operand(ctx, op_ptr, 1), "logic")));
    }
    if let Some(always) = Operation::get_op::<AlwaysFfNoResetOp>(op_ptr, ctx) {
        let target = required_attr(
            &always,
            ctx,
            always.get_attr_ff_nr_target(ctx),
            "ff_nr_target",
        )?;
        return Ok(Some((owned(target), operand(ctx, op_ptr, 1), "logic")));
    }
    if let Some(read) = Operation::get_op::<MemReadOp>(op_ptr, ctx) {
        let target = required_attr(
            &read,
            ctx,
            read.get_attr_memory_read_target(ctx),
            "memory_read_target",
        )?;
        return Ok(Some((owned(target), read.result(ctx), "logic")));
    }
    if let Some(comb) = Operation::get_op::<AlwaysCombOp>(op_ptr, ctx) {
        let target = required_attr(&comb, ctx, comb.get_attr_comb_target(ctx), "comb_target")?;
        return Ok(Some((owned(target), operand(ctx, op_ptr, 0), "logic")));
    }
    Ok(None)
}

/// Render the implemented SV operations in a verified `hw.module`.
///
/// Operations outside the implemented SV emission surface are omitted rather
/// than guessed. Callers should lower those operations before printing.
pub fn render_module(ctx: &Context, module: &ModuleOp) -> Result<String> {
    verify_op(module, ctx)?;
    let name = module.get_symbol_name(ctx);
    let mut output = format!("module {} (\n", name);
    let num_inputs = module.num_inputs(ctx);
    for index in 0..num_inputs {
        let input = module.get_input(ctx, index);
        let comma = if index.saturating_add(1) == num_inputs {
            ""
        } else {
            ","
        };
        output.push_str(&format!(
            "  input {} {}{}\n",
            sv_type(ctx, input)?,
            value_name(ctx, input),
            comma
        ));
    }
    output.push_str(");\n");
    let mut declarations = Vec::new();
    let mut declared_names = rustc_hash::FxHashSet::default();

    for index in 0..num_inputs {
        let input = module.get_input(ctx, index);
        declared_names.insert(value_name(ctx, input));
    }

    let mut statements = Vec::new();
    for op_ptr in module.get_body(ctx).deref(ctx).iter(ctx) {
        if let Some((target, value, kind)) = declaration(ctx, op_ptr)?
            && declared_names.insert(target.clone())
        {
            declarations.push(format!("{} {};", sv_decl_type(ctx, value, kind)?, target));
        }

        if Operation::is_op::<LogicDeclOp>(op_ptr, ctx)
            || Operation::is_op::<WireDeclOp>(op_ptr, ctx)
            || Operation::is_op::<RegDeclOp>(op_ptr, ctx)
        {
            continue;
        }

        if let Some(statement) = render_op(ctx, op_ptr)? {
            statements.push(statement);
        } else if !Operation::is_op::<crate::hw::ops::OutputOp>(op_ptr, ctx)
            && !Operation::is_op::<CompRegOp>(op_ptr, ctx)
            && !Operation::is_op::<FirRegOp>(op_ptr, ctx)
            && !Operation::is_op::<HLMemOp>(op_ptr, ctx)
            && !Operation::is_op::<HLMemReadOp>(op_ptr, ctx)
            && !Operation::is_op::<HLMemWriteOp>(op_ptr, ctx)
            && !Operation::is_op::<BinaryExprOp>(op_ptr, ctx)
            && !Operation::is_op::<UnaryExprOp>(op_ptr, ctx)
            && !Operation::is_op::<ConstantExprOp>(op_ptr, ctx)
            && !Operation::is_op::<MuxExprOp>(op_ptr, ctx)
            && !Operation::is_op::<ConcatExprOp>(op_ptr, ctx)
            && !Operation::is_op::<SliceExprOp>(op_ptr, ctx)
            && !Operation::is_op::<IndexExprOp>(op_ptr, ctx)
            && !Operation::is_op::<CaseOp>(op_ptr, ctx)
        {
            return verify_err!(
                op_ptr.deref(ctx).loc(),
                "SV printer does not support operation in module"
            );
        }
    }
    for declaration in declarations {
        output.push_str(&declaration);
        output.push('\n');
    }
    for statement in statements {
        output.push_str(&statement);
        output.push('\n');
    }
    output.push_str("endmodule\n");
    Ok(output)
}
