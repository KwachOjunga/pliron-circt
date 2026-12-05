//! Verilog/SystemVerilog front-end for `pliron-circt`.
//!
//! Imports the synthesizable subset defined in `docs/frontend_subset.md` into
//! the `hw`, `comb` and `seq` dialects. The pipeline is described in
//! [`driver`]; the language rules live in [`elab`] and [`link`].
//!
//! ```no_run
//! use pliron::context::Context;
//! use v_parser::{driver::compile_sources, link::DesignConfig};
//!
//! let mut ctx = Context::new();
//! let src = "module inv(input logic a, output logic y); assign y = ~a; endmodule";
//! let res = compile_sources(&mut ctx, &[("inv.sv", src)], &DesignConfig::default());
//! assert!(!res.has_errors, "{}", res.render_diagnostics());
//! ```

pub mod ast;
pub mod driver;
pub mod elab;
pub mod graph;
pub mod link;
pub mod lit;
pub mod passes;
pub mod plan;
pub mod print;
pub mod sim;
pub mod syntax;
