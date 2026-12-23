//! From [`Form::Synth`] to a strict AIG: nodes on `i1` with at most two
//! operands, without duplicates or constants
//! (`docs/synth_dialect.md`, "Canonical forms").

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
};

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
};

use super::{
    bit_blast::{bit_blast, erase_unused_routing},
    canonicalization::{Flatten, canonicalize_and_inv},
    forms::{Form, check_block},
    ops::{AndInvOp, Literal},
};
use crate::hw::cycles::check_comb_cycles;

/// Take `block` from [`Form::Synth`] to [`Form::StrictAig`]. Returns the
/// number of changes.
///
/// This is [`bit_blast`], then [`canonicalize_and_inv`] with
/// [`Flatten::Yes`], so that each AND is as wide as it can be, then
/// [`split_and_inv`], which chooses the trees, and then
/// [`canonicalize_and_inv`] with [`Flatten::No`]. In the result:
/// - no two nodes have the same literals (structural hashing);
/// - no node has a constant operand (constant propagation);
/// - every node, constant and routing op has a use.
///
/// Running it again changes nothing: a block that is already a strict AIG is
/// only canonicalized, and its trees stay as they are.
///
/// The block must verify and be in [`Form::Synth`].
pub fn lower_to_strict_aig(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    let mut count = 0usize;
    if check_block(ctx, block, Form::StrictAig).is_err() {
        count = count.saturating_add(bit_blast(ctx, block)?);
        count = count.saturating_add(canonicalize_and_inv(ctx, block, Flatten::Yes)?);
        count = count.saturating_add(split_and_inv(ctx, block)?);
    }
    count = count.saturating_add(canonicalize_and_inv(ctx, block, Flatten::No)?);
    Ok(count.saturating_add(erase_unused_routing(ctx, block)))
}

/// Replace every node in `block` that has more than two operands by a tree of
/// nodes that have two. Returns the number of nodes replaced.
///
/// The tree is as shallow as possible: it combines the two operands that
/// have the fewest nodes before them first, so a late operand is used near
/// the root. Buffers and inverters do not count as nodes here, because they
/// become edges.
///
/// Nodes may be of any width. The block must verify. In particular a
/// combinational cycle is an error.
pub fn split_and_inv(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    check_comb_cycles(ctx, block)?;
    // The number of nodes on the longest path to each value. Values that are
    // not here start a path.
    let mut levels: HashMap<Value, u32> = HashMap::new();
    let mut count = 0usize;
    for node in operands_first(ctx, block) {
        let result = node.result(ctx);
        let level = |levels: &HashMap<Value, u32>, v: Value| levels.get(&v).copied().unwrap_or(0);
        let literals = node.literals(ctx)?;
        if literals.len() <= 2 {
            let deepest = literals.iter().map(|(v, _)| level(&levels, *v)).max();
            let own = u32::from(literals.len() == 2);
            levels.insert(result, deepest.unwrap_or(0).saturating_add(own));
            continue;
        }

        let op = node.get_operation();
        let ty = result.get_type(ctx);
        let (loc, attributes) = {
            let old = op.deref(ctx);
            (old.loc(), old.attributes.clone())
        };
        // By level, then in the order of the operands, so that the result
        // does not depend on the hash of a value.
        let mut order = 0usize;
        let mut heap: BinaryHeap<Reverse<(u32, usize)>> = BinaryHeap::new();
        let mut waiting: HashMap<usize, Literal> = HashMap::new();
        for literal in literals {
            heap.push(Reverse((level(&levels, literal.0), order)));
            waiting.insert(order, literal);
            order = order.saturating_add(1);
        }
        let mut root = result;
        while let (Some(Reverse((_, a))), Some(Reverse((late, b)))) = (heap.pop(), heap.pop()) {
            let pair: Vec<Literal> = [a, b].iter().filter_map(|i| waiting.remove(i)).collect();
            let new = AndInvOp::new(ctx, &pair, ty);
            let new_op = new.get_operation();
            new_op.insert_before(ctx, op);
            new_op.deref_mut(ctx).set_loc(loc.clone());
            new_op.deref_mut(ctx).attributes = attributes.clone();
            new.set_inverted(ctx, pair.iter().map(|(_, inverted)| *inverted));
            root = new.result(ctx);
            let depth = late.saturating_add(1);
            levels.insert(root, depth);
            if heap.is_empty() {
                break;
            }
            heap.push(Reverse((depth, order)));
            waiting.insert(order, (root, false));
            order = order.saturating_add(1);
        }
        result.replace_all_uses_with(ctx, &root);
        Operation::erase(op, ctx);
        count = count.saturating_add(1);
    }
    Ok(count)
}

/// The nodes of `block`, each after the nodes that it reads. The body is a
/// graph, so this need not be their order in the block.
pub(crate) fn operands_first(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<AndInvOp> {
    let node = |op: Ptr<Operation>| Operation::get_op::<AndInvOp>(op, ctx);
    let mut sorted = Vec::new();
    let mut seen: HashSet<Ptr<Operation>> = HashSet::new();
    for start in block.deref(ctx).iter(ctx) {
        // An op is pushed a second time, to be taken after its operands.
        let mut stack = vec![(start, false)];
        while let Some((op, ready)) = stack.pop() {
            let Some(and) = node(op) else {
                continue;
            };
            if ready {
                sorted.push(and);
            } else if seen.insert(op) {
                stack.push((op, true));
                let defs: Vec<_> = op
                    .deref(ctx)
                    .operands()
                    .filter_map(|v| v.defining_op())
                    .collect();
                stack.extend(defs.into_iter().map(|def| (def, false)));
            }
        }
    }
    sorted
}
