//! From cells back to `synth`, to check a netlist (`docs/netlist_dialect.md`,
//! "Expansion").

use std::{collections::HashMap, num::NonZero};

use pliron::{
    builtin::{
        attributes::IntegerAttr,
        op_interfaces::SymbolOpInterface,
        types::{IntegerType, Signedness},
    },
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    utils::apint::APInt,
    value::Value,
    verify_err, verify_error,
};

use super::{
    attributes::{ActiveLevel, CellClass, CellRefAttr, ClockEdge, FlopAttr, FlopOutput, PinKind},
    cell::CellOp,
    check::{NetlistForm, check_netlist},
    library::{CellDefOp, LibraryOp},
    tie::TieOp,
};
use crate::{
    hw::{ConstantOp, ModuleOp},
    seq::{ClockGateOp, CompRegOp, FirRegOp},
    synth::AndInvOp,
};

/// Replace each cell in `module` by what its definition in `libraries` says it
/// does, and each tie by a constant. Returns the number of cells and ties.
///
/// Logic becomes `synth.and_inv`. A flop becomes one register, in the same place:
/// `seq.firreg` with an asynchronous reset if it has a clear or preset pin, and
/// `seq.compreg` if not. So the registers have the order of the flops.
///
/// A clock gate becomes `seq.clock_gate`.
///
/// This is for checking, and undoes no optimization. A cell without a function,
/// a flop of the falling edge, and one with both a clear and a preset are
/// errors, and then nothing is changed.
pub fn expand_cells(
    ctx: &mut Context,
    module: &ModuleOp,
    libraries: &[LibraryOp],
) -> Result<usize> {
    check_netlist(ctx, module, libraries, NetlistForm::Partial)?;
    let mut definitions = HashMap::new();
    for library in libraries {
        let name = library.get_symbol_name(ctx);
        for def in library.cells(ctx) {
            let reference = CellRefAttr {
                library: name.clone(),
                cell: def.get_symbol_name(ctx),
            };
            definitions.insert(reference, def);
        }
    }

    // Find out first whether all of it can be done.
    let mut cells = Vec::new();
    let mut ties = Vec::new();
    let mut gates = Vec::new();
    for op in module.get_body(ctx).deref(ctx).iter(ctx) {
        if let Some(cell) = Operation::get_op::<CellOp>(op, ctx) {
            let reference = cell.cell(ctx)?;
            let Some(def) = definitions.get(&reference).copied() else {
                return verify_err!(op.deref(ctx).loc(), "cell {} is unknown", reference.cell);
            };
            if def.class(ctx)? == CellClass::ClockGate {
                gates.push((cell, def));
                continue;
            }
            let reason = match (def.function(ctx), def.flop(ctx)) {
                (None, _) => "its function is not known",
                (_, Some(f)) if f.edge != ClockEdge::Rising => "it uses the falling edge",
                (_, Some(f)) if f.clear.is_some() && f.preset.is_some() => {
                    "it has both a clear and a preset"
                }
                _ => {
                    cells.push((cell, def));
                    continue;
                }
            };
            let loc = op.deref(ctx).loc();
            return verify_err!(loc, "cannot expand cell {}: {}", reference.cell, reason);
        }
        ties.extend(Operation::get_op::<TieOp>(op, ctx));
    }

    for (cell, def) in &gates {
        clock_gate_inputs(ctx, cell, def)?;
    }
    let count = cells.len().saturating_add(ties.len());
    let count = count.saturating_add(gates.len());
    for (cell, def) in gates {
        let (clock, enable) = clock_gate_inputs(ctx, &cell, &def)?;
        let op = cell.get_operation();
        let gate = ClockGateOp::new(ctx, clock, enable, clock.get_type(ctx));
        insert(ctx, &gate, op);
        let (old, new) = (op.deref(ctx).get_result(0), gate.result(ctx));
        replace(ctx, old, new);
        Operation::erase(op, ctx);
    }
    for (cell, def) in cells {
        expand_cell(ctx, cell.get_operation(), &def)?;
    }
    for tie in ties {
        let op = tie.get_operation();
        let constant = constant(ctx, op, tie.value(ctx)?);
        tie.result(ctx).replace_all_uses_with(ctx, &constant);
        Operation::erase(op, ctx);
    }
    Ok(count)
}

/// The clock and the enable of a clock gate. Its pin for testing must be 0, as the function
/// is not known otherwise.
fn clock_gate_inputs(ctx: &Context, cell: &CellOp, def: &CellDefOp) -> Result<(Value, Value)> {
    let loc = cell.loc(ctx);
    let (mut clock, mut enable) = (None, None);
    let nets: Vec<Value> = cell.get_operation().deref(ctx).operands().collect();
    for (pin, net) in def.inputs(ctx)?.iter().zip(nets) {
        match pin.kind {
            PinKind::Clock => clock = Some(net),
            PinKind::Data if enable.is_none() => enable = Some(net),
            PinKind::ScanEnable => {
                let tie = net.defining_op();
                let tie = tie.and_then(|op| Operation::get_op::<TieOp>(op, ctx));
                if tie.map(|tie| tie.value(ctx)).transpose()? != Some(false) {
                    return verify_err!(loc, "the test pin of a clock gate must be tied to 0");
                }
            }
            _ => return verify_err!(loc, "a clock gate has a pin that is not known"),
        }
    }
    let (Some(clock), Some(enable)) = (clock, enable) else {
        return verify_err!(loc, "a clock gate must have a clock and an enable");
    };
    Ok((clock, enable))
}

fn expand_cell(ctx: &mut Context, op: Ptr<Operation>, def: &CellDefOp) -> Result<()> {
    let nets: Vec<Value> = op.deref(ctx).operands().collect();
    let results: Vec<Value> = op.deref(ctx).results().collect();
    let Some(flop) = def.flop(ctx) else {
        let outputs = copy_function(ctx, op, def, &nets)?;
        for (old, new) in results.iter().zip(outputs) {
            replace(ctx, *old, new);
        }
        Operation::erase(op, ctx);
        return Ok(());
    };

    // The register comes first, as the next state may depend on the state.
    let mut sampled = Vec::new();
    for (pin, net) in def.inputs(ctx)?.iter().zip(&nets) {
        if matches!(
            pin.kind,
            PinKind::Data | PinKind::ScanIn | PinKind::ScanEnable
        ) {
            sampled.push(*net);
        }
    }
    let state = register(ctx, op, def, &flop, &nets)?;
    sampled.push(state);
    let next = copy_function(ctx, op, def, &sampled)?;
    let (Some(register), [next]) = (state.defining_op(), next.as_slice()) else {
        return verify_err!(op.deref(ctx).loc(), "a flop must have one next state");
    };
    // The data input of both kinds of register.
    let placeholder = register.deref(ctx).get_operand(1).defining_op();
    Operation::replace_operand(register, ctx, 1, *next);
    if let Some(unused) = placeholder.filter(|p| !p.deref(ctx).get_result(0).is_used(ctx)) {
        Operation::erase(unused, ctx);
    }

    let mut inverse = None;
    for (old, shows) in results.iter().zip(&flop.outputs) {
        let new = match shows {
            FlopOutput::State => state,
            FlopOutput::Inverse => *inverse.get_or_insert_with(|| {
                let i1 = state.get_type(ctx);
                let not = AndInvOp::new(ctx, &[(state, true)], i1);
                insert(ctx, &not, op);
                not.result(ctx)
            }),
        };
        replace(ctx, *old, new);
    }
    Operation::erase(op, ctx);
    Ok(())
}

/// Copy the function of `def` before `op`, with these values for its arguments.
/// Returns what it yields.
fn copy_function(
    ctx: &mut Context,
    op: Ptr<Operation>,
    def: &CellDefOp,
    arguments: &[Value],
) -> Result<Vec<Value>> {
    let loc = op.deref(ctx).loc();
    let missing = || verify_error!(loc.clone(), "the function of a cell is not complete");
    let block = def.function(ctx).ok_or_else(missing)?;
    let parameters = block.deref(ctx).arguments().collect::<Vec<_>>();
    let mut values: HashMap<Value, Value> = parameters
        .into_iter()
        .zip(arguments.iter().copied())
        .collect();
    // A cell definition is a graph, whose ops may be in any order.
    let mut parts: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    parts.retain(|part| {
        Operation::is_op::<AndInvOp>(*part, ctx) || Operation::is_op::<ConstantOp>(*part, ctx)
    });
    while !parts.is_empty() {
        let before = parts.len();
        let mut later = Vec::new();
        for part in parts {
            let copy = if let Some(node) = Operation::get_op::<AndInvOp>(part, ctx) {
                let literals = node.literals(ctx)?.into_iter();
                let known: Option<Vec<(Value, bool)>> = literals
                    .map(|(v, inverted)| Some((*values.get(&v)?, inverted)))
                    .collect();
                let Some(literals) = known else {
                    later.push(part);
                    continue;
                };
                let ty = node.result(ctx).get_type(ctx);
                let copy = AndInvOp::new(ctx, &literals, ty);
                insert(ctx, &copy, op);
                copy.result(ctx)
            } else {
                let constant = Operation::get_op::<ConstantOp>(part, ctx);
                let value = constant.and_then(|c| c.get_attr_value(ctx).map(|v| v.clone()));
                let Some(value) = value else {
                    return Err(missing());
                };
                let copy = ConstantOp::new(ctx, value);
                insert(ctx, &copy, op);
                copy.result(ctx)
            };
            values.insert(part.deref(ctx).get_result(0), copy);
        }
        if later.len() == before {
            return Err(missing());
        }
        parts = later;
    }
    let yielded = def.yielded(ctx);
    let outputs: Option<Vec<Value>> = yielded.iter().map(|v| values.get(v).copied()).collect();
    outputs.ok_or_else(missing)
}

/// Make the register of the flop `op`. Its data input is only a placeholder.
fn register(
    ctx: &mut Context,
    op: Ptr<Operation>,
    def: &CellDefOp,
    flop: &FlopAttr,
    nets: &[Value],
) -> Result<Value> {
    let pins = def.inputs(ctx)?;
    let mut inputs = pins.iter().zip(nets);
    let clock = inputs.clone().find(|(p, _)| p.kind == PinKind::Clock);
    let reset = match (&flop.clear, &flop.preset) {
        (Some(pin), _) => Some((pin, false)),
        (None, Some(pin)) => Some((pin, true)),
        (None, None) => None,
    };
    let Some((_, clock)) = clock else {
        return verify_err!(op.deref(ctx).loc(), "a flop must have a clock");
    };
    let i1 = PinKind::Data.net_type(ctx);
    let Some((pin, value)) = reset else {
        let placeholder = constant(ctx, op, false);
        let register = CompRegOp::new(ctx, *clock, placeholder, i1);
        insert(ctx, &register, op);
        return Ok(register.result(ctx));
    };
    let Some((_, net)) = inputs.find(|(p, _)| p.name == pin.pin) else {
        return verify_err!(op.deref(ctx).loc(), "a flop must have its reset pin");
    };
    let polarity = match pin.active {
        ActiveLevel::High => "active_high",
        ActiveLevel::Low => "active_low",
    };
    let value = constant(ctx, op, value);
    let polarity = polarity.to_string();
    let register = FirRegOp::new(ctx, *clock, value, *net, value, i1, true, polarity);
    insert(ctx, &register, op);
    Ok(register.result(ctx))
}

/// A constant bit before `op`.
fn constant(ctx: &mut Context, op: Ptr<Operation>, value: bool) -> Value {
    let i1 = IntegerType::get(ctx, 1, Signedness::Signless);
    let bit = APInt::from_u8(value.into(), NonZero::<usize>::MIN);
    let constant = ConstantOp::new(ctx, IntegerAttr::new(i1, bit));
    insert(ctx, &constant, op);
    constant.result(ctx)
}

/// Put `new` before `op`, with its location.
fn insert(ctx: &Context, new: &impl Op, op: Ptr<Operation>) {
    let loc = op.deref(ctx).loc();
    new.get_operation().insert_before(ctx, op);
    new.get_operation().deref_mut(ctx).set_loc(loc);
}

/// Let `new` take the place and, if it has none, the name of `old`.
fn replace(ctx: &Context, old: Value, new: Value) {
    if new.given_name(ctx).is_none() {
        new.set_name(ctx, old.given_name(ctx));
    }
    old.replace_all_uses_with(ctx, &new);
}
