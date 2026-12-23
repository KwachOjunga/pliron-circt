//! Gate G1: the imported IR behaves like the source RTL.
//!
//! For each reference design R1–R5, Verilator runs the original RTL under
//! the design's testbench and random stimulus, and writes a trace. The same
//! inputs then go into [`Sim`], running the IR that `v-parser` emits, and
//! every output must match on every cycle. Both forms of the import are
//! checked: flattened, and with the hierarchy kept. The flattened form is
//! checked again after its memories and `comb` ops are lowered to a strict AIG
//! in `synth`, once with the smallest networks and once with the fastest.
//!
//! Environment:
//!
//! - `G1_CYCLES`: cycles per design (default 10000; the CI gate uses 100000).
//! - `G1_LOWERED_CYCLES`: cycles per design for the lowered IR, from the start
//!   of the same trace (default 2000). It has many more ops to simulate.
//! - `G1_SEED`: stimulus seed (default 1).
//! - `G1_REQUIRE_VERILATOR=1`: fail when Verilator is missing. By default the
//!   comparisons are skipped, with a message.

use irsim::Sim;
use irsim::trace::{ReplayError, Summary, replay};
use pliron::{context::Context, op::verify_op};
use pliron_circt::{
    hw::ModuleOp,
    synth::{
        Adder, Flatten, Form, LowerOptions, Multiplier, canonicalize_and_inv, check_form,
        lower_comb, lower_memories, lower_to_strict_aig, remove_wires,
    },
};
use std::path::{Path, PathBuf};
use std::process::Command;
use v_parser::driver::{compile_sources, compile_sources_hierarchical, parse_design_config};
use v_parser::link::DesignConfig;

type Sources = Vec<(String, String)>;

fn designs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../designs")
}

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

fn sources(design: &str) -> Sources {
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
fn config(design: &str) -> DesignConfig {
    let text = std::fs::read_to_string(designs().join(design).join("config.toml")).expect("config");
    let mut c = parse_design_config(&text).expect("valid config");
    if matches!(design, "R3" | "R5") {
        c.reset = None;
        c.reset_async = None;
        c.reset_active_low = None;
    }
    c
}

/// Verilator's trace of the original RTL, or `None` without Verilator.
fn verilator_trace(design: &str) -> Option<String> {
    let installed = Command::new("verilator")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !installed {
        assert!(
            env("G1_REQUIRE_VERILATOR", "0") != "1",
            "gate G1 needs Verilator, and it is not installed"
        );
        eprintln!("verilator is not installed: skipping gate G1 for {design}");
        return None;
    }
    let trace = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("g1-{design}.txt"));
    let out = Command::new("make")
        .arg("-C")
        .arg(designs())
        .arg(format!("trace-{design}"))
        .arg(format!("CYCLES={}", env("G1_CYCLES", "10000")))
        .arg(format!("SEED={}", env("G1_SEED", "1")))
        .arg(format!("TRACE={}", trace.display()))
        .output()
        .expect("run make");
    assert!(
        out.status.success(),
        "make trace-{design} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Some(std::fs::read_to_string(&trace).expect("trace"))
}

/// The IR that is simulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ir {
    Flat,
    Hierarchical,
    /// Flat, with wires removed, memories lowered to registers and `comb`
    /// lowered to a strict AIG in `synth`.
    Lowered(LowerOptions),
}

const SMALL: LowerOptions = LowerOptions {
    adder: Adder::RippleCarry,
    multiplier: Multiplier::Array,
};
const FAST: LowerOptions = LowerOptions {
    adder: Adder::KoggeStone,
    multiplier: Multiplier::Wallace,
};

/// Lower everything to a strict AIG.
fn lower(ctx: &mut Context, modules: &[ModuleOp], options: LowerOptions) {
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

fn run(design: &str, srcs: &Sources, ir: Ir, trace: &str) -> Result<Summary, ReplayError> {
    let refs: Vec<(&str, &str)> = srcs.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let cfg = config(design);
    let mut ctx = Context::new();
    let res = if ir == Ir::Hierarchical {
        compile_sources_hierarchical(&mut ctx, &refs, &cfg)
    } else {
        compile_sources(&mut ctx, &refs, &cfg)
    };
    assert!(!res.has_errors, "{design}: {}", res.render_diagnostics());
    if let Ir::Lowered(options) = ir {
        lower(&mut ctx, &res.modules, options);
    }
    let top = cfg.top.expect("top in config.toml");
    let mut sim = Sim::new(&ctx, &res.modules, &top).expect("simulable");
    // R4's testbench wires tx to rx.
    let loopback: &[(&str, &str)] = if design == "R4" { &[("tx", "rx")] } else { &[] };
    replay(&mut sim, trace, loopback)
}

/// Run the gate on `design`. `max_partial` bounds the output values that may
/// hold don't-care bits, so that the gate cannot pass by skipping.
///
/// `mutation` is a change to the RTL that the gate must detect. It shows
/// that the stimulus reaches the logic and that the comparison can fail.
fn gate(design: &str, max_partial: usize, mutation: (&str, &str)) {
    let Some(trace) = verilator_trace(design) else {
        return;
    };
    let srcs = sources(design);
    let cycles: usize = env("G1_CYCLES", "10000").parse().expect("G1_CYCLES");
    let lowered_cycles: usize = env("G1_LOWERED_CYCLES", "2000")
        .parse()
        .expect("G1_LOWERED_CYCLES");
    for ir in [
        Ir::Flat,
        Ir::Hierarchical,
        Ir::Lowered(SMALL),
        Ir::Lowered(FAST),
    ] {
        // One line for each cycle.
        let (trace, cycles) = match ir {
            Ir::Lowered(_) => {
                let lines: Vec<&str> = trace.lines().take(lowered_cycles).collect();
                (lines.join("\n"), cycles.min(lowered_cycles))
            }
            _ => (trace.clone(), cycles),
        };
        let s = run(design, &srcs, ir, &trace).unwrap_or_else(|e| panic!("{design} ({ir:?}): {e}"));
        println!("G1 {design} ({ir:?}): {s:?}");
        assert!(s.cycles >= cycles, "{design}: only {} cycles", s.cycles);
        assert!(
            s.partial <= max_partial,
            "{design}: {} output values have don't-care bits",
            s.partial
        );
    }

    let (from, to) = mutation;
    let mut mutant = srcs;
    let hits: usize = mutant.iter().map(|(_, t)| t.matches(from).count()).sum();
    assert_eq!(hits, 1, "{design}: '{from}' must occur once");
    for (_, text) in &mut mutant {
        *text = text.replace(from, to);
    }
    match run(design, &mutant, Ir::Flat, &trace) {
        Err(ReplayError::Mismatch(_)) => {}
        other => panic!("{design}: the gate missed '{from}' -> '{to}': {other:?}"),
    }
}

#[test]
fn g1_r1() {
    gate("R1", 0, ("count + WIDTH'(1)", "count - WIDTH'(1)"));
}

#[test]
fn g1_r2() {
    gate("R2", 0, ("$signed(a) < $signed(b)", "a < b"));
}

/// `rdata` is not reset: it is unspecified until the first pop.
#[test]
fn g1_r3() {
    gate("R3", 100, ("push && !full", "push"));
}

#[test]
fn g1_r4() {
    gate("R4", 0, ("frame_error <= !rx_s", "frame_error <= rx_s"));
}

/// `wb_rd` and `wb_data` are not reset: they are unspecified until the first
/// instruction writes back.
#[test]
fn g1_r5() {
    gate("R5", 100, ("$signed(a) >>> shamt", "a >> shamt"));
}
