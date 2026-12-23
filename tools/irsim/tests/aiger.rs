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

use common::{FAST, SMALL, config, env, lower, sources};
use pliron::{context::Context, op::verify_op};
use pliron_circt::synth::{
    Aig, Form, InitialState, LowerOptions, aig_to_module, check_form, module_to_aig,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use v_parser::driver::compile_sources;

struct Tools {
    abc: String,
    yosys: String,
    /// Where the files of one design go.
    dir: PathBuf,
}

impl Tools {
    /// The pinned tools, or `None` if they are not installed.
    fn find(design: &str) -> Option<Self> {
        let flow = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tools.sh");
        let out = Command::new("bash")
            .arg("-c")
            .arg(r#"source "$1" && printf '%s\n%s\n' "$ABC" "$YOSYS""#)
            .arg("bash")
            .arg(flow)
            .output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let text = text.unwrap_or_default();
        let paths: Vec<&str> = text.lines().filter(|p| Path::new(p).exists()).collect();
        let [abc, yosys] = paths.as_slice() else {
            assert!(
                env("REQUIRE_TOOLS", "0") != "1",
                "ABC and Yosys are not installed: run 'make tools'"
            );
            eprintln!("ABC and Yosys are not installed: skipping {design}");
            return None;
        };
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("aiger-{design}"));
        std::fs::create_dir_all(&dir).expect("create the directory");
        Some(Tools {
            abc: abc.to_string(),
            yosys: yosys.to_string(),
            dir,
        })
    }

    fn write(&self, file: &str, aig: &Aig) {
        let bytes = aig.write().expect("a valid graph");
        std::fs::write(self.dir.join(file), bytes).expect("write the file");
    }

    fn run(&self, program: &str, flags: &[&str], commands: &str) -> String {
        let out = Command::new(program)
            .args(flags)
            .arg(commands)
            .current_dir(&self.dir)
            .output()
            .expect("run the tool");
        let text = [out.stdout, out.stderr].concat();
        let text = String::from_utf8_lossy(&text).into_owned();
        assert!(out.status.success(), "'{commands}' failed:\n{text}");
        text
    }

    /// Whether ABC proves that two files are equivalent. It must say either
    /// that they are or that they are not: its exit code is 0 also when it
    /// cannot read a file.
    fn equivalent(&self, a: &str, b: &str) -> bool {
        let text = self.run(&self.abc, &["-c"], &format!("cec {a} {b}"));
        let yes = text.contains("Networks are equivalent");
        assert!(
            yes || text.contains("Networks are NOT EQUIVALENT"),
            "ABC gave no answer for {a} and {b}:\n{text}"
        );
        yes
    }
}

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
    let Some(tools) = Tools::find(design) else {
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
