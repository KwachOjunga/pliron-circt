//! Boolean network dialect (`synth`) for [pliron].
//!
//! A technology-independent, bit-level And-Inverter Graph (AIG): the form a
//! design takes after `comb` has been decomposed into Boolean logic, and
//! before it is mapped onto library cells. State stays in `seq` registers.
//! See `docs/synth_dialect.md`.

pub(crate) mod aig_view;
pub(crate) mod aiger;
pub(crate) mod aiger_export;
pub(crate) mod aiger_import;
pub(crate) mod bit_blast;
pub(crate) mod builder;
pub(crate) mod canonicalization;
pub(crate) mod cuts;
pub(crate) mod forms;
pub(crate) mod lower_arith;
pub(crate) mod lower_comb;
pub(crate) mod lower_memory;
pub(crate) mod npn;
pub(crate) mod ops;
pub(crate) mod strict_aig;
pub(crate) mod sync_reset;
pub(crate) mod truth_table;
pub(crate) mod wires;

#[cfg(test)]
mod aig_tests;
#[cfg(test)]
mod aiger_tests;
#[cfg(test)]
mod cuts_tests;
#[cfg(test)]
mod lower_comb_tests;
#[cfg(test)]
pub(crate) mod npn_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod truth_table_tests;

// Re-exports
pub use aig_view::AigView;
pub use aiger::{Aig, AigLit, AigOutput, AigerError, Latch, LatchInit};
pub use aiger_export::{InitialState, module_to_aig};
pub use aiger_import::aig_to_module;
pub use bit_blast::bit_blast;
pub use canonicalization::{Flatten, canonicalize_and_inv};
pub use cuts::{Cut, CutLimits, CutSets, MAX_CUT_LEAVES, deepest_first};
pub use forms::{Form, check_form, is_bit_blasted, is_strict_aig, is_synth_form};
pub use lower_arith::{Adder, LowerOptions, Multiplier};
pub use lower_comb::{lower_comb, lower_comb_bitwise};
pub use lower_memory::{MAX_REGISTER_WORDS, lower_memories, lower_memory_to_macro};
pub use npn::{Connection, MAX_NPN_INPUTS, NpnClass, NpnTransform};
pub use ops::*;
pub use strict_aig::{lower_to_strict_aig, split_and_inv};
pub use sync_reset::lower_sync_resets;
pub use truth_table::{MAX_TABLE_INPUTS, TruthTable};
pub use wires::remove_wires;

use pliron::context::Context;

/// Register the `synth` dialect and its ops in [Context].
pub fn register(ctx: &mut Context) {
    ops::register(ctx);
}
