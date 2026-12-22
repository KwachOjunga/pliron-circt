//! Combinational logic dialect (`comb`) for [pliron].
//!
//! Provides zero-latency arithmetic, logical, comparison, and bit-level operations.

mod canonicalization;
pub(crate) mod eval;
pub(crate) mod ops;
pub(crate) mod types;
pub(crate) mod utils;

#[cfg(test)]
mod eval_tests;

// Re-exports
pub use eval::{CombFn, EvalError};
pub use ops::*;
pub use types::*;

use pliron::context::Context;

/// Register the `comb` dialect and its ops in [Context].
pub fn register(ctx: &mut Context) {
    ops::register(ctx);
}
