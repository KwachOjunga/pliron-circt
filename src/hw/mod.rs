//! Structural hardware dialect (`hw`) for [pliron].
//!
//! Models modules, hierarchy, ports, and hardware types.

pub mod cycles;
#[cfg(any(feature = "sv", feature = "netlist"))]
pub(crate) mod hierarchy;
pub(crate) mod ops;
pub(crate) mod types;
/// SV-emission legality checks; they read `seq` and `sv` ops.
#[cfg(feature = "sv")]
pub mod validation;

use pliron::context::Context;

// Re-exports
pub use ops::*;
pub use types::*;

#[cfg(feature = "sv")]
#[doc(inline)]
pub use validation::*;

/// Register the `hw` dialect, its types, and its ops in [Context].
pub fn register(ctx: &mut Context) {
    crate::hw::types::register(ctx);
    crate::hw::ops::register(ctx);
}
