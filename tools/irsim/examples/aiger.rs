//! Writes a design as a strict AIG, in the AIGER format. The arithmetic becomes
//! the smallest networks, or the fastest with `--fast`. The book
//! `pliron-circt-book` uses it to give a design to a tool of its own.
//!
//! ```text
//! cargo run -p irsim --example aiger -- [--fast] <top module> <file.aig> <file.sv>...
//! ```

use pliron::{context::Context, op::verify_op};
use pliron_circt::synth::{
    Adder, Flatten, InitialState, LowerOptions, Multiplier, canonicalize_and_inv, lower_comb,
    lower_memories, lower_to_strict_aig, module_to_aig, remove_wires,
};
use v_parser::{driver::compile_sources, link::DesignConfig};

const SMALL: LowerOptions = LowerOptions {
    adder: Adder::RippleCarry,
    multiplier: Multiplier::Array,
};
const FAST: LowerOptions = LowerOptions {
    adder: Adder::KoggeStone,
    multiplier: Multiplier::Wallace,
};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let fast = args.first().is_some_and(|a| a == "--fast");
    if fast {
        args.remove(0);
    }
    let options = if fast { FAST } else { SMALL };
    let [top, out, files @ ..] = args.as_slice() else {
        eprintln!("usage: aiger [--fast] <top module> <file.aig> <file.sv>...");
        std::process::exit(2);
    };
    let texts: Vec<String> = files
        .iter()
        .map(|f| std::fs::read_to_string(f).expect("read the source"))
        .collect();
    let sources: Vec<(&str, &str)> = files
        .iter()
        .zip(&texts)
        .map(|(f, t)| (f.as_str(), t.as_str()))
        .collect();
    let config = DesignConfig {
        top: Some(top.clone()),
        ..DesignConfig::default()
    };
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let result = compile_sources(&mut ctx, &sources, &config);
    let module = result
        .module
        .unwrap_or_else(|| panic!("{}", result.render_diagnostics()));
    let ctx = &mut ctx;
    let body = module.get_body(ctx);
    remove_wires(ctx, body).expect("remove wires");
    lower_memories(ctx, body).expect("lower memories");
    // The logic of an operation may contain other operations to lower.
    while lower_comb(ctx, body, options).expect("lower comb") > 0 {}
    canonicalize_and_inv(ctx, body, Flatten::Yes).expect("canonicalize");
    lower_to_strict_aig(ctx, body).expect("strict AIG");
    verify_op(&module, ctx).expect("the module verifies");
    let aig = module_to_aig(ctx, &module, InitialState::Unknown).expect("AIGER");
    println!(
        "{top}: {} inputs, {} ANDs",
        aig.inputs.len(),
        aig.ands.len()
    );
    std::fs::write(out, aig.write().expect("AIGER bytes")).expect("write");
}
