//! Combinational-cycle detection (`hw::cycles`) treats every op as passing
//! values from its operands to its results within the same instant, unless
//! the op implements [`StateBoundaryInterface`] and says that the path through
//! a given operand stops at it. A register is the typical example: its output
//! is the stored value, not its current input.
//!
//! The default is deliberately "combinational". An op that fails to
//! implement the interface can only make the check reject a loop that is
//! really broken by state, never accept a loop that is not (audit H6).
//! `netlist.cell` is the exception: only its library knows its paths, so it
//! breaks all of them here, and `netlist::check_netlist` finds its loops.
//!
//! Establish which ops break combinational paths.

use pliron::{
    context::{Context, Ptr},
    derive::op_interface,
    op::{Op, op_cast},
    operation::Operation,
    result::Result,
};

/// Ops whose results do not depend combinationally on some of their operands.
#[op_interface]
pub trait StateBoundaryInterface {
    /// Whether the combinational path from operand `index` to the results
    /// stops at this op (true for a value that is sampled into state).
    fn breaks_path(&self, ctx: &Context, index: usize) -> bool;

    fn verify(_op: &dyn Op, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// Whether the combinational path through operand `index` of `op` stops at
/// `op`. False for every op that does not implement [`StateBoundaryInterface`].
pub fn breaks_path(ctx: &Context, op: Ptr<Operation>, index: usize) -> bool {
    let op_dyn = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn StateBoundaryInterface>(op_dyn.as_ref())
        .is_some_and(|boundary| boundary.breaks_path(ctx, index))
}
