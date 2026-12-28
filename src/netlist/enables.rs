//! Registers that keep their value, as flops with an enable (`docs/netlist_dialect.md`,
//! "Flops with an enable").

use pliron::{
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    operation::Operation,
    result::Result,
    value::Value,
};

use super::{
    cover::{Cover, CoverEffort},
    flops::{choose, usable_flops},
    gate_set::GateSet,
    library::LibraryOp,
    nets::{Net, nets},
    registers::{Hold, Plan, RegisterOptions, replace_registers},
};
use crate::{
    comb::ConcatOp,
    hw::ModuleOp,
    synth::{Aig, AigLit, AigOutput, AndInvOp, Literal, bit_blast::erase_unused_nodes},
};

/// Use flops with an enable for the register bits that have their own value in front of
/// them, as `next = enable ? data : value`. The multiplexer goes away. Returns how many bits
/// there are.
///
/// This is done where it makes the area smaller: a flop with an enable must be smaller than
/// a flop and the cheapest cells of `gates` for the multiplexer together, even if the
/// inverses of its inputs cost nothing, and nothing else may read the multiplexer. A register with one such bit becomes flops as a whole, and the
/// others stay for [`map_registers`](super::map_registers).
///
/// The module must be a strict AIG, and comes before the mapping of its logic. The mappers
/// take the cells that this makes as given.
pub fn map_enables(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    gates: &GateSet,
    options: RegisterOptions,
) -> Result<usize> {
    let flops = usable_flops(ctx, library, options.scan)?;
    let Some(multiplexer) = multiplexer_area(gates) else {
        return Ok(0);
    };
    let mut plans = vec![];
    let mut count = 0_usize;
    let ops: Vec<Ptr<Operation>> = module.get_body(ctx).deref(ctx).iter(ctx).collect();
    for op in ops {
        // What cannot be mapped is an error for `map_registers`, not here.
        let Ok(Some(mut plan)) = Plan::new(ctx, op, &flops) else {
            continue;
        };
        for (bit, flop) in plan.flops.iter_mut().enumerate() {
            let Some(better) = choose(&flops, flop.reset, true) else {
                continue;
            };
            if better.reset != flop.reset || better.area >= flop.area + multiplexer {
                continue;
            }
            if let Some(hold) = find_hold(ctx, op, bit)? {
                *flop = better.clone();
                plan.holds.insert(bit, hold);
            }
        }
        if !plan.holds.is_empty() {
            count = count.saturating_add(plan.holds.len());
            plans.push(plan);
        }
    }
    if plans.is_empty() {
        return Ok(0);
    }
    replace_registers(ctx, module, library, &plans)?;
    erase_unused_nodes(ctx, module.get_body(ctx));
    Ok(count)
}

/// The least area that a multiplexer in front of a flop can take. `None` if the gates cannot
/// make one.
///
/// The enable and the data count as there in both polarities. The bits of a word share the
/// inverse of their enable, words share that of their data, and logic can often be mapped to
/// give the inverse at no cost. With a multiplexer on its own as the measure, the area of
/// real designs becomes larger.
fn multiplexer_area(gates: &GateSet) -> Option<f64> {
    let input = AigLit::new;
    let (enable, disable) = (input(1)?, input(2)?);
    let (data, inverse, state) = (input(3)?, input(4)?, input(5)?);
    let mut least: Option<f64> = None;
    for enable_of_load in [enable, !disable] {
        for enable_of_keep in [!enable, disable] {
            for data in [data, !inverse] {
                let load = [data, enable_of_load];
                let keep = [state, enable_of_keep];
                let aig = Aig {
                    inputs: vec![None; 5],
                    ands: vec![load, keep, [!input(7)?, !input(6)?]],
                    outputs: vec![AigOutput {
                        lit: !input(8)?,
                        name: None,
                    }],
                    ..Aig::default()
                };
                let cover = Cover::new(&aig, gates, CoverEffort::default()).ok()?;
                least = Some(least.map_or(cover.area(), |area| area.min(cover.area())));
            }
        }
    }
    least
}

/// What bit `bit` of the register `op` loads and when, if it keeps its value otherwise and
/// nothing else reads the logic for that.
fn find_hold(ctx: &Context, op: Ptr<Operation>, bit: usize) -> Result<Option<Hold>> {
    let input = op.deref(ctx).get_operand(1);
    if input
        .defining_op()
        .is_some_and(|word| Operation::is_op::<ConcatOp>(word, ctx) && !is_read_once(ctx, input))
    {
        return Ok(None);
    }
    let Some((next, _)) = nets(ctx, input)?.get(bit).copied() else {
        return Ok(None);
    };
    let state = (op.deref(ctx).get_result(0), bit);
    let is_state = |v: Value| -> Result<bool> {
        let nets: Vec<Net> = nets(ctx, v)?;
        Ok(nets == [state])
    };

    let Some((inverted, [a, b])) = own_and(ctx, (next, false))? else {
        return Ok(None);
    };
    // Both operands are inverted ANDs: next = !(!x & !y) = x | y, or its inverse.
    let (Some((true, x)), Some((true, y))) = (own_and(ctx, a)?, own_and(ctx, b)?) else {
        return Ok(None);
    };
    for (load, keep) in [(x, y), (y, x)] {
        for (state, off) in [(keep[0], keep[1]), (keep[1], keep[0])] {
            // For next = x | y the state is read as it is, and for the inverse inverted.
            let (state, off) = (resolve(ctx, state)?, resolve(ctx, off)?);
            if state.1 == inverted || !is_state(state.0)? {
                continue;
            }
            for (enable, data) in [(load[0], load[1]), (load[1], load[0])] {
                let (enable, data) = (resolve(ctx, enable)?, resolve(ctx, data)?);
                let same = nets(ctx, enable.0)? == nets(ctx, off.0)?;
                if same && enable.1 != off.1 {
                    let data = (data.0, data.1 == inverted);
                    return Ok(Some(Hold { data, enable }));
                }
            }
        }
    }
    Ok(None)
}

/// The literal behind nodes with one operand.
fn resolve(ctx: &Context, (mut v, mut inverted): Literal) -> Result<Literal> {
    while let Some(node) = node(ctx, v) {
        let literals = node.literals(ctx)?;
        let [(operand, inverts)] = literals.as_slice() else {
            break;
        };
        (v, inverted) = (*operand, inverted != *inverts);
    }
    Ok((v, inverted))
}

/// Whether a literal inverts the AND behind it, and the operands of that. `None` if it
/// is none, or if anything else reads it or a node on the way to it.
fn own_and(ctx: &Context, (mut v, mut inverted): Literal) -> Result<Option<(bool, [Literal; 2])>> {
    while let Some(node) = node(ctx, v) {
        if !is_read_once(ctx, v) {
            return Ok(None);
        }
        match node.literals(ctx)?.as_slice() {
            [(operand, inverts)] => (v, inverted) = (*operand, inverted != *inverts),
            [a, b] => return Ok(Some((inverted, [*a, *b]))),
            _ => return Ok(None),
        }
    }
    Ok(None)
}

fn node(ctx: &Context, v: Value) -> Option<AndInvOp> {
    Operation::get_op::<AndInvOp>(v.defining_op()?, ctx)
}

fn is_read_once(ctx: &Context, v: Value) -> bool {
    v.uses(ctx).len() == 1
}
