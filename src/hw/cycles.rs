//! Combinational cycle detection for `hw.module` bodies (audit H4, H6).
//!
//! An `hw.module` body is a graph region, so an op may use a value defined
//! later in the block, or its own result. That makes loops expressible, and a
//! loop with no state element on it has no hardware meaning: its value at an
//! instant depends on itself.
//!
//! Every op is assumed to pass values combinationally from operands to
//! results, except where it implements
//! [`StateBoundaryInterface`](crate::state_boundary::StateBoundaryInterface)
//! and says the path through an operand stops there (registers, registered
//! memory reads). Assuming "combinational" by default keeps the check sound:
//! an op that forgets the interface can make it reject a loop that state
//! really breaks, never accept a loop that it does not.
//!
//! Known limitation: `hw.instance` is treated as combinational from every
//! input to every output, because the callee's internal paths are not
//! analysed. A loop through an instance whose callee registers that path is
//! therefore reported as a cycle.

use std::collections::HashMap;

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    operation::Operation,
    result::Result,
    verify_err,
};

use crate::state_boundary::breaks_path;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// On the current search path.
    OnPath,
    /// Fully explored; no cycle through it.
    Done,
}

/// The ops in `body` that `op` depends on combinationally: the defining ops
/// of its operands whose path does not stop at `op`, restricted to `body`.
fn combinational_deps(
    ctx: &Context,
    body: Ptr<BasicBlock>,
    op: Ptr<Operation>,
    breaks_path: &dyn Fn(Ptr<Operation>, usize) -> bool,
) -> Vec<Ptr<Operation>> {
    let operands: Vec<_> = op.deref(ctx).operands().collect();
    operands
        .into_iter()
        .enumerate()
        .filter(|&(index, _)| !breaks_path(op, index))
        .filter_map(|(_, value)| value.defining_op())
        .filter(|def| def.deref(ctx).get_parent_block() == Some(body))
        .collect()
}

/// The ops on a cycle, as `a -> b -> ... -> a`. Long cycles show the first
/// and last few ops only, so the message stays readable.
fn describe_cycle(ctx: &Context, cycle: &[Ptr<Operation>]) -> String {
    const SHOWN: usize = 4;
    let name = |op: &Ptr<Operation>| Operation::get_opid(*op, ctx).to_string();
    let mut parts: Vec<String> = if cycle.len() <= 2 * SHOWN {
        cycle.iter().map(name).collect()
    } else {
        let head = cycle.iter().take(SHOWN).map(name);
        let tail = cycle
            .iter()
            .skip(cycle.len().saturating_sub(SHOWN))
            .map(name);
        head.chain(std::iter::once("...".to_string()))
            .chain(tail)
            .collect()
    };
    if let Some(first) = cycle.first() {
        parts.push(name(first));
    }
    parts.join(" -> ")
}

/// Fail if `body` contains a combinational cycle, naming the ops on it.
///
/// The search is an iterative depth-first search with an explicit stack, so
/// long chains cannot overflow the call stack.
pub fn check_comb_cycles(ctx: &Context, body: Ptr<BasicBlock>) -> Result<()> {
    check_comb_cycles_with(ctx, body, &|op, index| breaks_path(ctx, op, index))
}

/// [`check_comb_cycles`], where the caller says whether the path through
/// operand `index` of an op stops there. For ops whose paths depend on more than
/// the op itself.
pub(crate) fn check_comb_cycles_with(
    ctx: &Context,
    body: Ptr<BasicBlock>,
    breaks_path: &dyn Fn(Ptr<Operation>, usize) -> bool,
) -> Result<()> {
    let ops: Vec<Ptr<Operation>> = body.deref(ctx).iter(ctx).collect();
    let mut mark: HashMap<Ptr<Operation>, Mark> = HashMap::with_capacity(ops.len());

    for &root in &ops {
        if mark.contains_key(&root) {
            continue;
        }
        // Each frame is an op and its remaining combinational dependencies.
        let mut stack: Vec<(Ptr<Operation>, Vec<Ptr<Operation>>)> =
            vec![(root, combinational_deps(ctx, body, root, breaks_path))];
        mark.insert(root, Mark::OnPath);

        while let Some((node, deps)) = stack.last_mut() {
            let node = *node;
            let Some(dep) = deps.pop() else {
                mark.insert(node, Mark::Done);
                stack.pop();
                continue;
            };
            match mark.get(&dep) {
                Some(Mark::Done) => {}
                Some(Mark::OnPath) => {
                    let start = stack.iter().position(|(n, _)| *n == dep).unwrap_or(0);
                    let cycle: Vec<Ptr<Operation>> = stack
                        .get(start..)
                        .unwrap_or(&[])
                        .iter()
                        .map(|(n, _)| *n)
                        .collect();
                    return verify_err!(
                        dep.deref(ctx).loc(),
                        "combinational cycle with no state element ({} ops): {}",
                        cycle.len(),
                        describe_cycle(ctx, &cycle)
                    );
                }
                None => {
                    mark.insert(dep, Mark::OnPath);
                    let deps = combinational_deps(ctx, body, dep, breaks_path);
                    stack.push((dep, deps));
                }
            }
        }
    }
    Ok(())
}
