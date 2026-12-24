//! Gate G3: the Verilog netlist of each reference design R1–R5 is equivalent to
//! its source, for every input and every state.
//!
//! This is about the file that place and route gets. Yosys reads the source, and
//! it reads the netlist with the Verilog models of the cells that come with
//! sky130. Neither our importer, our reader of Liberty files, nor our lowering is
//! on that path:
//!
//! ```text
//! source ──Yosys──► graph ─────────────────────────────┐
//!    │                                                  ├─► equal?
//!    └─► import, synth, map, write ──► netlist.v ──Yosys──► graph
//!                                       cell models ──┘
//! ```
//!
//! **What is proved** is what `g2.rs` explains, with the flops of the netlist as
//! our state. The function `h`, from the state of the netlist to that of the
//! source, comes from our own IR before mapping. A wrong `h` can make the
//! proof fail, but cannot make it succeed for designs that differ.
//!
//! The other half of the gate is `map.rs`: with each cell replaced by its function
//! in our library, the netlist is equal to the graph before mapping. If both this
//! gate and that one fail, the mapping is wrong. If only this one does, look at
//! the written text, or for a cell whose Liberty function and Verilog model differ.
//!
//! **Who proves it.** ABC, which also chose the cells. So for R1–R4 the solver of
//! Yosys has to agree. It does not finish for R5 in a reasonable time.
//!
//! **What is assumed or checked in another way:**
//! - `flow/sky130_primitives.v` replaces the primitives in the models of flops and
//!   muxes, which Yosys cannot read.
//! - As in G2, asynchronous resets are treated as synchronous, and which registers
//!   have one is compared.
//! - All flops must have the clock of the design, and use its rising edge.
//!
//! With `REQUIRE_TOOLS=1` the gate fails when the tools are missing. By default
//! it is skipped, with a message.

mod common;

use common::mapping::{Mapper, sized};
use common::proof::{Proof, Verdict};
use common::tools::Tools;

/// Run the gate on `design`. It must also detect each of `BUGS` in the netlist.
fn gate(design: &str) {
    let Some(tools) = Tools::find("g3", design) else {
        return;
    };
    let proof = Proof::new(&tools, design, Mapper::Abc);
    let text = &proof.text;
    for (what, change) in BUGS {
        let wrong = change(text);
        assert_ne!(&wrong, text, "{design}: {what}");
        assert_eq!(proof.prove(&wrong), Verdict::Differs, "{design}: {what}");
    }
    if design == "R4" {
        let wrong = wait_for_the_clock(text);
        assert_eq!(proof.prove(&wrong), Verdict::OtherResets);
    }
    // The last, so that its files are the ones that stay.
    assert_eq!(proof.prove(text), Verdict::Equal, "{design}");
}

/// The same with the cells that `map_for_area` and `map_for_delay` choose, and for
/// those after `size_cells`. That the proof finds a wrong
/// cell does not depend on who chose it.
fn gate_own(design: &str) {
    for (test, mapper) in [
        ("g3-own", Mapper::Own),
        ("g3-delay", Mapper::OwnDelay),
        ("g3-sized", sized(design)),
    ] {
        let Some(tools) = Tools::find(test, design) else {
            return;
        };
        let proof = Proof::new(&tools, design, mapper);
        assert_eq!(proof.prove(&proof.text), Verdict::Equal, "{design}");
    }
}

type Change = fn(&str) -> String;

const BUGS: [(&str, Change); 3] = [
    ("another cell", |text| text.replacen("nand2_1", "nor2_1", 1)),
    ("two flops with exchanged inputs", |text| {
        let nets: Vec<String> = flop_lines(text).map(|l| net(l, "D")).collect();
        let first = &nets[0];
        let second = nets.iter().find(|n| *n != first).expect("another net");
        exchange(text, &format!(".D({first})"), &format!(".D({second})"))
    }),
    ("two flops with exchanged outputs", |text| {
        let nets: Vec<String> = flop_lines(text).map(|l| net(l, "Q")).collect();
        exchange(
            text,
            &format!(".Q({})", nets[0]),
            &format!(".Q({})", nets[1]),
        )
    }),
];

fn flop_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| l.contains("__df"))
}

/// The net on `pin` in this line.
fn net(line: &str, pin: &str) -> String {
    let (_, rest) = line.split_once(&format!(".{pin}(")).expect("the pin");
    rest.split_once(')').expect("its end").0.to_string()
}

fn exchange(text: &str, a: &str, b: &str) -> String {
    let text = text.replace(a, "\0").replace(b, a);
    text.replace('\0', b)
}

/// Give the first flop with an asynchronous reset to 0 a synchronous one. In a graph
/// these look the same.
fn wait_for_the_clock(text: &str) -> String {
    let line = flop_lines(text).find(|l| l.contains("__dfrtp_1 "));
    let line = line.expect("a flop with a reset to 0");
    let (d, reset, q) = (net(line, "D"), net(line, "RESET_B"), net(line, "Q"));
    let name = line.split_whitespace().nth(1).expect("a name");
    let new = format!(
        "  wire gated;\n  \
         sky130_fd_sc_hd__and2_1 gate (.A({d}), .B({reset}), .X(gated));\n  \
         sky130_fd_sc_hd__dfxtp_1 {name} (.CLK(clk), .D(gated), .Q({q}));"
    );
    text.replace(line, &new)
}

#[test]
fn g3_r1() {
    gate("R1");
}

#[test]
fn g3_r2() {
    gate("R2");
}

#[test]
fn g3_r3() {
    gate("R3");
}

#[test]
fn g3_r4() {
    gate("R4");
}

#[test]
fn g3_r5() {
    gate("R5");
}

#[test]
fn g3_r1_own_mapper() {
    gate_own("R1");
}

#[test]
fn g3_r2_own_mapper() {
    gate_own("R2");
}

#[test]
fn g3_r3_own_mapper() {
    gate_own("R3");
}

#[test]
fn g3_r4_own_mapper() {
    gate_own("R4");
}

#[test]
fn g3_r5_own_mapper() {
    gate_own("R5");
}
