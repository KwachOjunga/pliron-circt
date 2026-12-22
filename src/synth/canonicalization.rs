//! Canonicalization of `synth.and_inv` networks.
//!
//! Every rule preserves the Boolean function of each value that is used
//! outside the network. For one node:
//!
//! - an operand that is itself a buffer or inverter is read through, so
//!   inversions sit on edges;
//! - constant operands are combined into one, placed last. All-ones is
//!   dropped, and all-zeros makes the node the constant 0;
//! - `and(x, x) -> x`, and `and(x, ~x) -> 0`;
//! - operands are sorted by the position of their definition in the block;
//! - a node that is just `x` is replaced by `x`;
//! - optionally ([`Flatten`]), a non-inverted operand that is an AND with no
//!   other use is merged into the node.
//!
//! Across the block, nodes with the same literals are merged (structural
//! hashing), and unused nodes are erased.

use core::num::NonZero;
use std::collections::HashMap;

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    utils::apint::APInt,
    value::Value,
    verify_error,
};

use super::ops::{AndInvOp, Literal, literal_value};
use crate::{
    comb::{eval::get_constant_value, types::get_integer_width},
    hw::{ConstantOp, cycles::check_comb_cycles},
};

/// Whether to merge an AND into the AND that is its only user.
///
/// Flattening exposes more simplifications, but it makes nodes wider than two
/// operands. Use [`Flatten::No`] to keep a strict AIG strict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flatten {
    Yes,
    No,
}

/// What a node simplifies to.
enum Simplified {
    /// An existing value.
    Value(Value),
    Constant(APInt),
    /// An AND of these literals and, unless it is all-ones, a constant.
    And(Vec<Literal>, ConstantOperand),
}

enum ConstantOperand {
    None,
    /// Already an operand, not inverted.
    Existing(Value),
    New(APInt),
}

fn and_inv(ctx: &Context, v: Value) -> Option<AndInvOp> {
    Operation::get_op::<AndInvOp>(v.defining_op()?, ctx)
}

/// Follow buffers and inverters from a literal to what they read.
fn read_through(ctx: &Context, literal: Literal) -> Result<Literal> {
    let (mut v, mut inverted) = literal;
    // This ends because the block has no combinational cycle.
    while let Some(and) = and_inv(ctx, v) {
        let [(x, flag)] = and.literals(ctx)?[..] else {
            break;
        };
        v = x;
        inverted ^= flag;
    }
    Ok((v, inverted))
}

fn simplify(
    ctx: &Context,
    node: &AndInvOp,
    flatten: Flatten,
    position: &HashMap<Value, usize>,
) -> Result<Simplified> {
    let bad = |what: String| verify_error!(node.loc(ctx), "synth.and_inv: {}", what);
    let width = get_integer_width(ctx, node.result(ctx).get_type(ctx))?;
    let width = NonZero::new(width as usize).ok_or_else(|| bad("zero width".into()))?;
    let ones = APInt::umax(width);

    let mut constant = ones.clone();
    let mut existing = ConstantOperand::None;
    let mut literals: Vec<Literal> = Vec::new();
    let mut pending = node.literals(ctx)?;
    while let Some(literal) = pending.pop() {
        let (v, inverted) = read_through(ctx, literal)?;
        if let Some(c) = get_constant_value(ctx, v) {
            let c = literal_value(&c, inverted).map_err(|e| bad(e.to_string()))?;
            let combined = constant.and(&c);
            // Reuse the operand if it alone is the combined constant.
            existing = if combined == c && !inverted {
                ConstantOperand::Existing(v)
            } else if combined == constant {
                existing
            } else {
                ConstantOperand::New(combined.clone())
            };
            constant = combined;
            continue;
        }
        // Only a direct operand: behind a buffer, the one use is the
        // buffer's, and the buffer may have many.
        if flatten == Flatten::Yes
            && (v, inverted) == literal
            && !inverted
            && v.num_uses(ctx) == 1
            && let Some(inner) = and_inv(ctx, v)
        {
            pending.extend(inner.literals(ctx)?);
            continue;
        }
        literals.push((v, inverted));
    }

    if constant.is_zero() {
        return Ok(Simplified::Constant(constant));
    }
    let at = |v: &Value| position.get(v).copied().unwrap_or(usize::MAX);
    literals.sort_by_key(|(v, inverted)| (at(v), *inverted));
    literals.dedup();
    let complementary = literals
        .iter()
        .zip(literals.iter().skip(1))
        .any(|(a, b)| a.0 == b.0);
    if complementary {
        return Ok(Simplified::Constant(APInt::zero(width)));
    }
    if constant == ones {
        return Ok(match literals[..] {
            [] => Simplified::Constant(ones),
            [(x, false)] => Simplified::Value(x),
            _ => Simplified::And(literals, ConstantOperand::None),
        });
    }
    Ok(match literals[..] {
        [] => Simplified::Constant(constant),
        _ => Simplified::And(literals, existing),
    })
}

/// Insert `hw.constant value` before `mark`.
fn insert_constant(ctx: &mut Context, value: APInt, mark: Ptr<Operation>) -> Result<Value> {
    let width = u32::try_from(value.bw())
        .map_err(|_| verify_error!(mark.deref(ctx).loc(), "constant is too wide"))?;
    let ty = IntegerType::get(ctx, width, Signedness::Signless);
    let c = ConstantOp::new(ctx, IntegerAttr::new(ty, value));
    c.get_operation().insert_before(ctx, mark);
    Ok(c.result(ctx))
}

/// Canonicalize every `synth.and_inv` in `block`, until nothing changes.
/// Returns the number of changes. See the module documentation for the rules.
///
/// The block must verify. In particular a combinational cycle is an error.
pub fn canonicalize_and_inv(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    flatten: Flatten,
) -> Result<usize> {
    check_comb_cycles(ctx, block)?;
    let mut count = 0usize;
    loop {
        let changes = canonicalize_once(ctx, block, flatten)?;
        if changes == 0 {
            return Ok(count);
        }
        count = count.saturating_add(changes);
    }
}

/// Erase the nodes without uses. Users come after what they use, so going
/// backwards erases a whole unused cone in one pass.
fn erase_unused(ctx: &mut Context, block: Ptr<BasicBlock>) -> usize {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    let mut count = 0usize;
    for op in ops.into_iter().rev() {
        let unused = Operation::get_op::<AndInvOp>(op, ctx)
            .is_some_and(|node| !node.result(ctx).is_used(ctx));
        if unused {
            Operation::erase(op, ctx);
            count = count.saturating_add(1);
        }
    }
    count
}

/// One pass over the block. Returns the number of changes.
pub(super) fn canonicalize_once(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    flatten: Flatten,
) -> Result<usize> {
    let mut changes = erase_unused(ctx, block);
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    let mut position: HashMap<Value, usize> = HashMap::new();
    let args: Vec<Value> = block.deref(ctx).arguments().collect();
    let results = ops
        .iter()
        .flat_map(|op| op.deref(ctx).results().collect::<Vec<_>>());
    for (i, v) in args.into_iter().chain(results).enumerate() {
        position.insert(v, i);
    }

    // Nodes already visited, by their literals.
    let mut hashed: HashMap<Vec<Literal>, AndInvOp> = HashMap::new();
    for op in ops {
        // Each op is erased only on its own visit, so `op` is still valid.
        let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) else {
            continue;
        };
        let result = node.result(ctx);
        if !result.is_used(ctx) {
            Operation::erase(op, ctx);
            changes = changes.saturating_add(1);
            continue;
        }

        let replacement = match simplify(ctx, &node, flatten, &position)? {
            Simplified::Value(v) => v,
            Simplified::Constant(c) => insert_constant(ctx, c, op)?,
            Simplified::And(mut literals, constant) => {
                match constant {
                    ConstantOperand::None => {}
                    ConstantOperand::Existing(v) => literals.push((v, false)),
                    ConstantOperand::New(c) => literals.push((insert_constant(ctx, c, op)?, false)),
                }
                // An operand of a hashed node may have been replaced since,
                // so check that it still has these literals.
                let same = match hashed.get(&literals) {
                    Some(other) if other.literals(ctx)? == literals => Some(other.result(ctx)),
                    _ => None,
                };
                if let Some(same) = same {
                    same
                } else if literals == node.literals(ctx)? {
                    hashed.insert(literals, node);
                    continue;
                } else {
                    let new = AndInvOp::new(ctx, &literals, result.get_type(ctx));
                    let new_op = new.get_operation();
                    new_op.insert_before(ctx, op);
                    // Keep the location and any debug attributes.
                    let (loc, attributes) = {
                        let old = op.deref(ctx);
                        (old.loc(), old.attributes.clone())
                    };
                    new_op.deref_mut(ctx).set_loc(loc);
                    new_op.deref_mut(ctx).attributes = attributes;
                    new.set_inverted(ctx, literals.iter().map(|(_, inv)| *inv));
                    let v = new.result(ctx);
                    if let Some(at) = position.get(&result).copied() {
                        position.insert(v, at);
                    }
                    hashed.insert(literals, new);
                    v
                }
            }
        };
        result.replace_all_uses_with(ctx, &replacement);
        Operation::erase(op, ctx);
        changes = changes.saturating_add(1);
    }
    Ok(changes)
}
