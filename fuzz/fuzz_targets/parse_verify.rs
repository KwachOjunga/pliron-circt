//! Any text that parses must verify to `Ok` or to an `Err`, never panic.
//!
//! This is the fuzzed form of `tests/verifier_totality.rs` (audit H1): the
//! parser accepts any operand count, result count and attribute set, so every
//! verifier has to cope with arbitrarily malformed ops.

#![no_main]

use libfuzzer_sys::fuzz_target;
use pliron::{
    combine::Parser,
    common_traits::Verify,
    context::Context,
    irfmt::parsers::spaced,
    location::Source,
    operation::Operation,
    parsable::{State, state_stream_from_iterator},
};

fuzz_target!(|text: &str| {
    // Known upstream bug in pliron 0.18.0: its identifier parser accepts any
    // Unicode letter, but `Identifier::try_from` accepts only ASCII, and the
    // parser panics on the mismatch (`identifier.rs:195`, "Something is wrong
    // in our Identifier parser"). Skip non-ASCII input so the target keeps
    // exercising this crate's verifiers. See docs/testing.md.
    if !text.is_ascii() {
        return;
    }
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let stream = state_stream_from_iterator(text.chars(), State::new(&mut ctx, Source::InMemory));
    // Take the op out of the parse result first: the error type borrows the
    // parser state, which holds `ctx` mutably.
    let parsed = spaced(Operation::top_level_parser())
        .parse(stream)
        .ok()
        .map(|(op, _)| op);
    if let Some(op) = parsed {
        // A verification error is the expected outcome for bad input; only a
        // panic is a bug.
        let _ = op.deref(&ctx).verify(&ctx);
    }
});
