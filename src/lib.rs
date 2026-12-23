//! Hardware dialects for [pliron].

#[cfg(feature = "comb")]
pub mod comb;
#[cfg(feature = "hw")]
pub mod hw;
#[cfg(feature = "netlist")]
pub mod netlist;
#[cfg(feature = "seq")]
pub mod seq;
#[cfg(feature = "sv")]
pub mod sv;
#[cfg(feature = "synth")]
pub mod synth;

#[cfg(test)]
#[cfg(feature = "hw")]
pub(crate) mod test_support;

#[cfg(any(feature = "hw", feature = "seq"))]
mod attr_utils;

/// Internal APIs exposed only to the fuzz targets in `fuzz/`
/// (feature `fuzzing`). Not a stable API.
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub mod fuzzing {
    /// `comb` constant evaluation, for differential fuzzing.
    pub mod eval {
        pub use crate::comb::eval::*;
    }
}

pub mod state_boundary;
pub mod type_class;

use pliron::context::Context;

pub use pliron;

/// Register the `comb` dialect (and the `hw` dialect it builds on) in [Context].
#[cfg(feature = "comb")]
pub fn register_comb(ctx: &mut Context) {
    comb::register(ctx);
}

/// Register the `hw` dialect in [Context].
#[cfg(feature = "hw")]
pub fn register_hw(ctx: &mut Context) {
    hw::register(ctx);
}

/// Register the `seq` dialect in [Context].
#[cfg(feature = "seq")]
pub fn register_seq(ctx: &mut Context) {
    seq::register(ctx);
}

/// Register the `sv` dialect in [Context].
#[cfg(feature = "sv")]
pub fn register_sv(ctx: &mut Context) {
    sv::register(ctx);
}

/// Register the `synth` dialect in [Context].
#[cfg(feature = "synth")]
pub fn register_synth(ctx: &mut Context) {
    synth::register(ctx);
}

/// Register the `netlist` dialect in [Context].
#[cfg(feature = "netlist")]
pub fn register_netlist(ctx: &mut Context) {
    netlist::register(ctx);
}

/// Register every hardware dialect enabled by this build's features.
pub fn register_all(ctx: &mut Context) {
    #[cfg(feature = "hw")]
    hw::register(ctx);
    #[cfg(feature = "comb")]
    comb::register(ctx);
    #[cfg(feature = "seq")]
    seq::register(ctx);
    #[cfg(feature = "sv")]
    sv::register(ctx);
    #[cfg(feature = "synth")]
    synth::register(ctx);
    #[cfg(feature = "netlist")]
    netlist::register(ctx);
    let _ = ctx;
}
