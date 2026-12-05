//! The eight passes of the front-end, in order. See [`crate::driver`].

pub mod pass1_cmdline;
pub mod pass2_load;
pub mod pass3_parse;
pub mod pass4_resolve;
pub mod pass5_liveness;
pub mod pass6_elaborate;
pub mod pass7_emit;
pub mod pass8_verify;

pub use pass1_cmdline::{CmdOptions, FileEntry, Pass1Output, run_pass1};
pub use pass2_load::{LoadedFile, Pass2Output, load_in_memory_str, load_single_file, run_pass2};
pub use pass3_parse::{ParsedUnit, Pass3Output, make_defines_map, run_pass3};
pub use pass4_resolve::{Pass4Output, ResolvedDef, run_pass4};
pub use pass5_liveness::{LibraryContext, Pass5Output, run_pass5};
pub use pass6_elaborate::{Pass6Output, run_pass6};
pub use pass7_emit::{
    Pass7HierOutput, Pass7Output, module_names, run_pass7, run_pass7_hierarchical,
};
pub use pass8_verify::{Pass8Output, run_pass8};
