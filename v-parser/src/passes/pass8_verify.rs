//! Pass 8: verify the emitted IR and sort the diagnostics.
//!
//! A verifier failure is an importer bug unless it reports a property of the
//! design (the cycle check runs earlier, as FE303). It is reported under the
//! driver's own code, not as a language error.

use crate::plan::{Diagnostic, SourceSpan, codes};
use pliron::{context::Context, op::verify_op};
use pliron_circt::hw::{ModuleOp, validation::validate_module};

pub struct Pass8Output {
    pub diagnostics: Vec<Diagnostic>,
    pub has_errors: bool,
}

pub fn run_pass8(
    ctx: &Context,
    module: Option<&ModuleOp>,
    mut diagnostics: Vec<Diagnostic>,
) -> Pass8Output {
    if let Some(m) = module {
        if let Err(err) = verify_op(m, ctx) {
            diagnostics.push(Diagnostic::error(
                codes::VERIFY.0,
                SourceSpan::UNKNOWN,
                format!("emitted IR does not verify: {err}"),
            ));
        } else if let Err(err) = validate_module(ctx, m) {
            diagnostics.push(Diagnostic::error(
                codes::VERIFY.0,
                SourceSpan::UNKNOWN,
                format!("emitted module does not validate: {err}"),
            ));
        }
    }
    diagnostics.sort();
    diagnostics.dedup();
    let has_errors = diagnostics.iter().any(|d| d.is_error());
    Pass8Output {
        diagnostics,
        has_errors,
    }
}
