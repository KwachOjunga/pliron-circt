//! The cuts of the EPFL and ISCAS'85 circuits.
//!
//! - The function of a cut gives the value of its node, for random inputs.
//! - The time grows in step with the graph: eight copies of a circuit take about
//!   eight times as long as one.
//!
//! Unit tests in `src/synth/cuts_tests.rs` compare the cuts of small graphs with all
//! that there are.
//!
//! Needs `make benchmarks`. With `REQUIRE_TOOLS=1` the test fails without them. By
//! default it is skipped, with a message.

mod common;

use std::time::{Duration, Instant};

use common::circuits::{Circuit, files};
use common::tools::benchmarks;
use pliron_circt::synth::{Aig, AigLit, AigView, CutLimits, CutSets, deepest_first};

/// 64 random values for each variable, one in each bit.
fn simulate(aig: &Aig) -> Vec<u64> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut values = vec![0];
    for _ in &aig.inputs {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        values.push(state);
    }
    for [a, b] in &aig.ands {
        let value = |lit: &AigLit| {
            let value = values[lit.var() as usize];
            if lit.is_inverted() { !value } else { value }
        };
        values.push(value(a) & value(b));
    }
    values
}

/// Find the cuts, and return the time it takes.
fn cuts(aig: &Aig) -> (AigView, CutSets, Duration) {
    let view = AigView::new(aig).expect("a graph");
    let start = Instant::now();
    let sets = CutSets::new(&view, CutLimits::default(), deepest_first(&view));
    let time = start.elapsed();
    (view, sets, time)
}

fn check(circuit: &Circuit) {
    let (view, sets, time) = cuts(&circuit.aig);
    let values = simulate(&circuit.aig);
    // About 2000 nodes of each circuit.
    let nodes = circuit.aig.ands.len();
    for var in view.ands().step_by(nodes / 2000 + 1) {
        for cut in sets.of(var) {
            let function = cut.function().expect("a function");
            for bit in 0..64 {
                let leaves = cut.leaves().iter().enumerate();
                let row = leaves.fold(0, |row, (i, leaf)| {
                    row | ((values[*leaf as usize] >> bit & 1) as usize) << i
                });
                let expected = values[var as usize] >> bit & 1 == 1;
                assert_eq!(
                    function.row(row),
                    expected,
                    "{} {var} {cut:?}",
                    circuit.name
                );
            }
        }
    }
    let each = sets.count() as f64 / nodes as f64;
    let time = time.as_secs_f64() * 1e6 / nodes as f64;
    let name = &circuit.name;
    println!("{name}: {nodes} nodes, {each:.1} cuts and {time:.2} µs for each");
}

#[test]
fn cuts_have_the_function_of_their_node() {
    let Some(dir) = benchmarks() else { return };
    for suite in ["iscas85", "epfl"] {
        for circuit in files(&dir.join(suite)) {
            check(&circuit);
        }
    }
}

/// `count` copies of a graph next to each other.
fn copies(aig: &Aig, count: u32) -> Aig {
    let (inputs, ands) = (aig.inputs.len() as u32, aig.ands.len() as u32);
    let mut all = Aig {
        inputs: vec![None; aig.inputs.len() * count as usize],
        ..Aig::default()
    };
    for copy in 0..count {
        let lit = |lit: &AigLit| {
            let var = match lit.var() {
                0 => 0,
                var if var <= inputs => var + copy * inputs,
                var => var + (count - 1) * inputs + copy * ands,
            };
            AigLit::new(var)
                .expect("a literal")
                .invert_if(lit.is_inverted())
        };
        all.ands
            .extend(aig.ands.iter().map(|[a, b]| [lit(a), lit(b)]));
    }
    all
}

#[test]
fn the_time_is_linear_in_the_nodes() {
    let Some(dir) = benchmarks() else { return };
    let circuits = files(&dir.join("epfl"));
    let sin = circuits.iter().find(|c| c.name == "sin").expect("sin");
    let eight = copies(&sin.aig, 8);
    // The shortest of three, as something else may run.
    let time = |aig: &Aig| (0..3).map(|_| cuts(aig).2).min().expect("a time");
    let (small, large) = (time(&sin.aig), time(&eight));
    let ratio = large.as_secs_f64() / small.as_secs_f64();
    println!("sin takes {small:?}, and eight of it {large:?}: {ratio:.1} times");
    // It would be 64 if the time were quadratic.
    assert!((4.0..16.0).contains(&ratio), "{ratio}");
}
