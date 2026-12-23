//! The AIGER files of the reference designs R1–R5, checked with the pinned
//! ABC and Yosys (`make tools`).
//!
//! For each design, lowered with the smallest networks and with the fastest:
//!
//! - ABC proves that the two files are equivalent, and finds a wrong next
//!   state and a wrong output;
//! - a file that ABC has optimized and written can be imported, and ABC
//!   proves that the module is equivalent to the original;
//! - Yosys reads the file, and ABC proves that what it writes is equivalent.
//!
//! ABC matches the registers by name and compares their next states, so this is
//! a check of combinational logic.
//!
//! With `REQUIRE_TOOLS=1` the test fails when the tools are missing. By
//! default it is skipped, with a message.

mod common;

use common::tools::Tools;
use common::{FAST, SMALL, config, lower, sources};
use pliron::{context::Context, op::verify_op};
use pliron_circt::synth::{
    Aig, Form, InitialState, LowerOptions, aig_to_module, check_form, module_to_aig,
};
use v_parser::driver::compile_sources;

/// Import `design` and export it as AIGER.
fn export(design: &str, options: LowerOptions) -> Aig {
    let srcs = sources(design);
    let refs: Vec<(&str, &str)> = srcs.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let mut ctx = Context::new();
    let res = compile_sources(&mut ctx, &refs, &config(design));
    assert!(!res.has_errors, "{design}: {}", res.render_diagnostics());
    lower(&mut ctx, &res.modules, options);
    let [module] = res.modules.as_slice() else {
        panic!("{design}: expected one flat module");
    };
    let aig = module_to_aig(&ctx, module, InitialState::Unknown).expect("export");
    let read = Aig::read(&aig.write().expect("write")).expect("read");
    assert_eq!(read, aig, "{design}: the file must keep the graph");
    assert_eq!(
        import(&aig),
        aig,
        "{design}: the module must keep the graph"
    );
    aig
}

/// Make `aig` a module, and export that.
fn import(aig: &Aig) -> Aig {
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let name = "imported".try_into().expect("a name");
    let module = aig_to_module(&mut ctx, aig, name).expect("import");
    verify_op(&module, &ctx).expect("the module verifies");
    check_form(&ctx, &module, Form::StrictAig).expect("strict AIG");
    module_to_aig(&ctx, &module, InitialState::Unknown).expect("export")
}

fn check(design: &str) {
    let Some(tools) = Tools::find("aiger", design) else {
        return;
    };
    let small = export(design, SMALL);
    let sizes = (small.latches.len(), small.ands.len());
    println!("{design}: {} latches, {} ANDs", sizes.0, sizes.1);
    tools.write("small.aig", &small);
    tools.write("fast.aig", &export(design, FAST));
    assert!(tools.equivalent("small.aig", "fast.aig"), "{design}");

    let mut wrong = small.clone();
    let latch = wrong.latches.last_mut().expect("a latch");
    latch.next = !latch.next;
    tools.write("wrong.aig", &wrong);
    assert!(!tools.equivalent("small.aig", "wrong.aig"), "{design}");
    let mut wrong = small.clone();
    let output = wrong.outputs.last_mut().expect("an output");
    output.lit = !output.lit;
    tools.write("wrong.aig", &wrong);
    assert!(!tools.equivalent("small.aig", "wrong.aig"), "{design}");

    // The file of a previous run must not be taken for this one.
    for file in ["abc.aig", "yosys.aig"] {
        let _ = std::fs::remove_file(tools.dir.join(file));
    }
    let optimize = "read small.aig; strash; dc2; write_aiger -s abc.aig";
    tools.run(&tools.abc, &["-c"], optimize);
    let bytes = std::fs::read(tools.dir.join("abc.aig")).expect("ABC writes the file");
    let optimized = Aig::read(&bytes).expect("a file that ABC wrote");
    assert_eq!(optimized.latches.len(), small.latches.len(), "{design}");
    assert_eq!(optimized.inputs, small.inputs, "{design}: input names");
    tools.write("back.aig", &import(&optimized));
    assert!(tools.equivalent("small.aig", "back.aig"), "{design}");

    // Yosys changes the order of the latches, so each one needs a name.
    let mut named = small;
    for (index, latch) in named.latches.iter_mut().enumerate() {
        latch.name = Some(format!("latch_{index}"));
    }
    tools.write("named.aig", &named);
    // Yosys has an explicit clock, which it would write as an input.
    let copy = "read_aiger -clk_name clock named.aig; formalff -clk2ff; \
                delete -port w:clock; simplemap; opt_clean; \
                write_aiger -symbols yosys.aig";
    tools.run(&tools.yosys, &["-q", "-p"], copy);
    let bytes = std::fs::read(tools.dir.join("yosys.aig")).expect("Yosys writes the file");
    let mut copied = Aig::read(&bytes).expect("a file that Yosys wrote");
    assert_eq!(copied.latches.len(), named.latches.len(), "{design}");
    // A register that is also an output has both names, in
    // either order: "latch_0 count[0]".
    for name in copied.latches.iter_mut().filter_map(|l| l.name.as_mut()) {
        let own = name.split(' ').find(|n| n.starts_with("latch_"));
        *name = own.expect("the name of the latch").to_string();
    }
    tools.write("copied.aig", &copied);
    assert!(tools.equivalent("named.aig", "copied.aig"), "{design}");
}

#[test]
fn r1() {
    check("R1");
}

#[test]
fn r2() {
    check("R2");
}

#[test]
fn r3() {
    check("R3");
}

#[test]
fn r4() {
    check("R4");
}

#[test]
fn r5() {
    check("R5");
}
