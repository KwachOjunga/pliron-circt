//! `irsim`: a cycle simulator for `hw` / `comb` / `seq` IR.
//!
//! It executes the IR itself: `comb` ops through the same evaluators as the
//! constant folder ([`pliron_circt::comb::CombFn`]), and `seq` ops by their
//! contracts in `docs/seq_dialect.md`. Gate G1 uses it to check that an
//! imported design behaves like its source in Verilator (`tests/g1.rs`).
//!
//! - [`word`]: values that know which of their bits are don't-cares.
//! - [`sim`]: elaboration of the modules, and the simulator.
//! - [`trace`]: replay of a recorded trace.

pub mod sim;
pub mod trace;
pub mod word;

pub use sim::{Sim, SimError};
pub use word::Word;
