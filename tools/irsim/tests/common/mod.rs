//! The reference designs R1–R5, for the tests that import them.

// Each test uses only some of this.
#![allow(dead_code)]

pub mod circuits;
pub mod equations;
pub mod flow;
pub mod gate_sim;
pub mod mapping;
pub mod package;
pub mod proof;
pub mod signoff;
pub mod tools;

use pliron::{context::Context, op::verify_op};
use pliron_circt::{
    hw::ModuleOp,
    synth::{
        Adder, Flatten, Form, LowerOptions, Multiplier, canonicalize_and_inv, check_form,
        lower_comb, lower_memories, lower_to_strict_aig, remove_wires,
    },
};
use std::path::{Path, PathBuf};
use v_parser::driver::parse_design_config;
use v_parser::link::DesignConfig;

pub type Sources = Vec<(String, String)>;

pub fn designs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../designs")
}

pub fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

pub fn sources(design: &str) -> Sources {
    let mut files: Vec<PathBuf> = std::fs::read_dir(designs().join(design).join("rtl"))
        .expect("rtl directory")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "sv"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("read rtl");
            (p.display().to_string(), text)
        })
        .collect()
}

/// The design's config. R3 and R5 leave some registers unreset in a process
/// with a synchronous reset, which cannot be imported as a declared reset
/// (FE412, decision D1). They import with the reset as ordinary logic.
pub fn config(design: &str) -> DesignConfig {
    let text = std::fs::read_to_string(designs().join(design).join("config.toml")).expect("config");
    let mut c = parse_design_config(&text).expect("valid config");
    if matches!(design, "R3" | "R5") {
        c.reset = None;
        c.reset_async = None;
        c.reset_active_low = None;
    }
    c
}

pub const SMALL: LowerOptions = LowerOptions {
    adder: Adder::RippleCarry,
    multiplier: Multiplier::Array,
};
pub const FAST: LowerOptions = LowerOptions {
    adder: Adder::KoggeStone,
    multiplier: Multiplier::Wallace,
};

/// Lower everything to a strict AIG.
pub fn lower(ctx: &mut Context, modules: &[ModuleOp], options: LowerOptions) {
    for m in modules {
        let body = m.get_body(ctx);
        remove_wires(ctx, body).expect("remove wires");
        lower_memories(ctx, body).expect("lower memories");
        assert!(lower_comb(ctx, body, options).expect("lower") > 0);
        canonicalize_and_inv(ctx, body, Flatten::Yes).expect("canonicalize");
        verify_op(m, ctx).expect("the lowered module verifies");
        check_form(ctx, m, Form::Synth).expect("synth form");
        assert_eq!(lower_comb(ctx, body, options).expect("lower"), 0);
        lower_to_strict_aig(ctx, body).expect("strict AIG");
        check_form(ctx, m, Form::StrictAig).expect("strict AIG");
        assert_eq!(lower_to_strict_aig(ctx, body).expect("strict AIG"), 0);
    }
}

/// A change to the RTL of `design` that a gate must detect: the text to
/// replace, and the text to replace it with.
pub fn mutation(design: &str) -> (&'static str, &'static str) {
    match design {
        "R1" => ("count + WIDTH'(1)", "count - WIDTH'(1)"),
        "R2" => ("$signed(a) < $signed(b)", "a < b"),
        "R3" => ("push && !full", "push"),
        "R4" => ("frame_error <= !rx_s", "frame_error <= rx_s"),
        "R5" => ("$signed(a) >>> shamt", "a >> shamt"),
        _ => panic!("{design} has no mutation"),
    }
}

/// `sources` with one change, whose text must occur once.
pub fn mutate(mut sources: Sources, (from, to): (&str, &str)) -> Sources {
    let hits: usize = sources.iter().map(|(_, t)| t.matches(from).count()).sum();
    assert_eq!(hits, 1, "'{from}' must occur once");
    for (_, text) in &mut sources {
        *text = text.replace(from, to);
    }
    sources
}
