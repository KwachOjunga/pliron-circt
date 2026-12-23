//! Mapping constants to tie cells (`docs/netlist_dialect.md`, "Constants and
//! fanout").

use std::collections::{HashMap, HashSet};

use pliron::{
    builtin::op_interfaces::SymbolOpInterface,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
    verify_err,
};

use super::{
    attributes::{CellClass, CellRefAttr},
    library::{LibraryOp, area},
    names::InstanceNames,
    tie::TieOp,
};
use crate::{
    comb::{ConcatOp, types::get_integer_width},
    hw::{ConstantOp, ModuleOp},
    synth::bit_blast::{bit_of, erase_unused_routing},
};

/// Give every constant in `module` a tie cell of `library`. Returns the number
/// of instances that this makes.
///
/// An `hw.constant` that is left, for example at an output, becomes a
/// `netlist.tie`. All uses of a value share one tie, unless they had one of
/// their own before. The smallest tie cell with an output that has the value is
/// taken. A tie that has a cell keeps it, and one without uses is erased.
///
/// The module must be in [`NetlistForm::Partial`](super::NetlistForm::Partial)
/// without registers, whose reset values are constants and not nets. On an error
/// it is not changed.
pub fn map_ties(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp) -> Result<usize> {
    let body = module.get_body(ctx);
    let ops: Vec<Ptr<Operation>> = body.deref(ctx).iter(ctx).collect();
    let mut constants = Vec::new();
    let mut ties = Vec::new();
    for op in ops {
        let used = |ctx: &Context| op.deref(ctx).results().any(|r| r.is_used(ctx));
        if super::check::is_unmapped_logic(ctx, op) {
            return verify_err!(
                op.deref(ctx).loc(),
                "{} must be mapped before constants are",
                Operation::get_opid(op, ctx)
            );
        }
        if let Some(constant) = Operation::get_op::<ConstantOp>(op, ctx)
            && used(ctx)
        {
            constants.push(constant);
        }
        if let Some(tie) = Operation::get_op::<TieOp>(op, ctx) {
            ties.push(tie);
        }
    }

    // Find the cells for all the values before anything changes.
    let mut wanted: HashSet<bool> = HashSet::new();
    for tie in &ties {
        if tie.cell(ctx).is_none() {
            wanted.insert(tie.value(ctx)?);
        }
    }
    let mut words = Vec::new();
    for constant in constants {
        let v = constant.result(ctx);
        let width = get_integer_width(ctx, v.get_type(ctx))?;
        let bits: Option<Vec<bool>> = constant
            .get_attr_value(ctx)
            .and_then(|c| (0..width).map(|i| bit_of(&c.value(), i)).collect());
        let Some(bits) = bits else {
            return verify_err!(constant.loc(ctx), "a constant without a value");
        };
        for bit in &bits {
            wanted.insert(*bit);
        }
        words.push((constant, bits));
    }
    let mut cells: HashMap<bool, CellRefAttr> = HashMap::new();
    for value in [false, true] {
        if !wanted.contains(&value) {
            continue;
        }
        let Some(cell) = tie_cell(ctx, library, value)? else {
            return verify_err!(
                module.loc(ctx),
                "library @{} has no tie cell for the constant {}",
                library.get_symbol_name(ctx),
                u8::from(value)
            );
        };
        cells.insert(value, cell);
    }

    let mut shared: HashMap<bool, Value> = HashMap::new();
    for (constant, bits) in words {
        let op = constant.get_operation();
        let loc = op.deref(ctx).loc();
        let mut nets = Vec::new();
        for bit in bits {
            nets.push(*shared.entry(bit).or_insert_with(|| {
                let tie = TieOp::new(ctx, bit);
                tie.get_operation().insert_before(ctx, op);
                tie.get_operation().deref_mut(ctx).set_loc(loc.clone());
                ties.push(tie);
                tie.result(ctx)
            }));
        }
        let old = constant.result(ctx);
        let new = if let [net] = nets.as_slice() {
            *net
        } else {
            // The first operand is the highest.
            nets.reverse();
            let ty = old.get_type(ctx);
            let word = ConcatOp::new(ctx, nets, ty);
            word.get_operation().insert_before(ctx, op);
            word.get_operation().deref_mut(ctx).set_loc(loc);
            word.result(ctx)
        };
        old.replace_all_uses_with(ctx, &new);
    }
    super::registers::flatten_concats(ctx, module);
    erase_unused_routing(ctx, body);

    let mut names = InstanceNames::new(ctx, module);
    let mut count = 0usize;
    for tie in ties {
        if tie.cell(ctx).is_some() {
            continue;
        }
        if !tie.result(ctx).is_used(ctx) {
            Operation::erase(tie.get_operation(), ctx);
            continue;
        }
        let value = tie.value(ctx)?;
        if let Some(cell) = cells.get(&value) {
            let name = names.named(if value { "tie_high" } else { "tie_low" });
            tie.map(ctx, cell.clone(), &name);
            count = count.saturating_add(1);
        }
    }
    Ok(count)
}

/// The smallest tie cell with an output that is `value`.
fn tie_cell(ctx: &Context, library: &LibraryOp, value: bool) -> Result<Option<CellRefAttr>> {
    let mut best: Option<(f64, CellRefAttr)> = None;
    for def in library.cells(ctx) {
        if def.is_dont_use(ctx)
            || def.class(ctx)? != CellClass::Tie
            || TieOp::output_with(ctx, &def, value)?.is_none()
        {
            continue;
        }
        let area = area(ctx, &def);
        if best.as_ref().is_none_or(|(least, _)| area < *least) {
            let cell = CellRefAttr {
                library: library.get_symbol_name(ctx),
                cell: def.get_symbol_name(ctx),
            };
            best = Some((area, cell));
        }
    }
    Ok(best.map(|(_, cell)| cell))
}
