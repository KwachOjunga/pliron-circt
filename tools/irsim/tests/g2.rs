//! Gate G2: the strict AIG of each reference design R1–R5 is equivalent to
//! its source, for every input and every state.
//!
//! G1 compares simulations. This is a proof, by ABC, and the reader of the
//! source is Yosys, which shares no code with `v-parser`.
//!
//! **What is proved.** Our registers need not be those of the source: R3
//! keeps its read data in three registers where the source has one. So the
//! registers are not paired. Instead, a function `h` gives the state of the
//! source for each state of ours. For every state `s` of ours and input `i`:
//!
//! ```text
//! out_source(h(s), i)  = out_ours(s, i)
//! next_source(h(s), i) = h(next_ours(s, i))
//! ```
//!
//! By induction, a run of ours from `s` has the outputs of a run of the source
//! from `h(s)`, forever. This is one combinational check.
//!
//! `h` is found by name: the importer makes an `hw.wire` for each variable of
//! the source, whose value is a function of our registers. A wrong `h` can make
//! the proof fail, but cannot make it succeed for designs that differ.
//!
//! **What is assumed or checked in another way:**
//! - Where the source gives `x`, Yosys takes 0. The design that is proved equal
//!   is then one of those that the source allows.
//! - AIGER has no asynchronous resets. Both sides treat them as synchronous,
//!   and the sets of registers that have one are compared.
//! - AIGER has no clocks. Yosys must find only rising edges, and the export
//!   allows only one clock.
//!
//! With `REQUIRE_TOOLS=1` the gate fails when the tools are missing. By default
//! it is skipped, with a message.

mod common;

use common::equations::{build, names, obligations, read_source};
use common::tools::Tools;
use common::{FAST, SMALL, Sources, mutate, mutation, sources};
use std::collections::BTreeSet;

/// Run the gate on `design`. It must also detect each of `bugs`, which are
/// changes to the RTL that we import, and the bug of gate G1.
fn gate(design: &str, bugs: &[(&str, &str)]) {
    let Some(tools) = Tools::find("g2", design) else {
        return;
    };
    let (source, is_async) = read_source(&tools, design);
    // R4 has the asynchronous reset. Without this, two empty sets could agree.
    assert_eq!(!is_async.is_empty(), design == "R4", "{is_async:?}");
    let wanted: BTreeSet<&str> = source.latches.iter().flat_map(|l| names(&l.name)).collect();
    let prove = |srcs: &Sources, options| {
        let ours = build(design, srcs, options, &wanted);
        assert_eq!(ours.is_async, is_async, "{design}: asynchronous resets");
        let (left, right) = obligations(&source, &ours);
        tools.write("left.aig", &left);
        tools.write("right.aig", &right);
        println!(
            "G2 {design}: {} registers in the source, {} in ours, {} equations",
            source.latches.len(),
            ours.aig.latches.len(),
            left.outputs.len()
        );
        tools.equivalent("left.aig", "right.aig")
    };
    let srcs = sources(design);
    for options in [SMALL, FAST] {
        assert!(prove(&srcs, options), "{design} ({options:?}) differs");
    }
    // Every one of these is wrong only in some state, or only after a clock
    // edge.
    for change in bugs.iter().copied().chain([mutation(design)]) {
        assert!(
            !prove(&mutate(srcs.clone(), change), SMALL),
            "{design}: the gate missed {change:?}"
        );
    }
}

#[test]
fn g2_r1() {
    gate("R1", &[("count <= '0", "count <= 8'd1")]);
}

#[test]
fn g2_r2() {
    gate("R2", &[("next = a ^ b", "next = a | b")]);
}

#[test]
fn g2_r3() {
    gate(
        "R3",
        &[
            ("mem[wr_ptr] <= wdata", "mem[rd_ptr] <= wdata"),
            ("rvalid <= do_pop", "rvalid <= pop"),
            ("rdata  <= mem[rd_ptr]", "rdata  <= mem[wr_ptr]"),
        ],
    );
}

#[test]
fn g2_r4() {
    gate(
        "R4",
        &[
            ("sync <= 2'b11", "sync <= 2'b01"),
            ("rx_s = sync[1]", "rx_s = sync[0]"),
        ],
    );
}

#[test]
fn g2_r5() {
    gate("R5", &[("regs[i] <= result", "regs[i] <= rs1_val")]);
}
