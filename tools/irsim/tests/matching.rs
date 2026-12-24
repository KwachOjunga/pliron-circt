//! The cuts of the EPFL and ISCAS'85 circuits, matched to the cells of
//! `sky130_fd_sc_hd`.
//!
//! - A cut is matched exactly if its function is one that a cell of the library can
//!   compute with inverters. This test finds these functions in its own way: it
//!   evaluates each cell for every order and every inversion of its inputs.
//! - Each gate that is found computes the function when it is connected as said.
//!
//! Needs `make tools` and `make benchmarks`. With `REQUIRE_TOOLS=1` the test fails
//! without them. By default it is skipped, with a message.

mod common;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use common::circuits::files;
use common::mapping::{CORNER, library};
use common::tools::{benchmarks, liberty_files};
use pliron::context::Context;
use pliron_circt::netlist::{Abc, CutMatch, GateSet};
use pliron_circt::synth::{AigView, Cut, CutLimits, CutSets, TruthTable, deepest_first};

/// All orders of `0..count`.
fn orders(count: usize) -> Vec<Vec<usize>> {
    let Some(last) = count.checked_sub(1) else {
        return vec![vec![]];
    };
    let mut all = vec![];
    for order in orders(last) {
        for at in 0..count {
            let mut order = order.clone();
            order.insert(at, last);
            all.push(order);
        }
    }
    all
}

/// The rows of every function that the gates can compute, by the number of inputs.
fn reachable(set: &GateSet) -> HashSet<(usize, u64)> {
    let gates: HashSet<&TruthTable> = set.gates().map(|g| &g.function).collect();
    let mut found = HashSet::new();
    for gate in gates {
        let inputs = gate.inputs();
        let rows: Vec<bool> = (0..1 << inputs).map(|r| gate.row(r)).collect();
        for order in orders(inputs) {
            // Where each row of the new function is in the gate.
            let place = |row: usize| -> usize {
                let pins = order.iter().enumerate();
                pins.map(|(pin, from)| (row >> from & 1) << pin).sum()
            };
            let places: Vec<usize> = (0..rows.len()).map(place).collect();
            for inverted in 0..rows.len() {
                let bits = places.iter().enumerate();
                let word: u64 = bits.map(|(r, p)| u64::from(rows[p ^ inverted]) << r).sum();
                let all = u64::MAX >> (64 - rows.len());
                found.insert((inputs, word));
                found.insert((inputs, !word & all));
            }
        }
    }
    found
}

/// The rows of a function, without repetition.
fn rows(function: &TruthTable) -> u64 {
    (0..1 << function.inputs())
        .map(|r| u64::from(function.row(r)) << r)
        .sum()
}

/// Check the match of one cut. Returns whether it has a cell.
fn check(set: &GateSet, reachable: &HashSet<(usize, u64)>, cut: &Cut) -> bool {
    let function = cut.function().expect("a function");
    let (needed, support) = function.without_unused();
    let found = set.match_cut(cut);
    if support.len() < 2 {
        assert!(matches!(
            found,
            Some(CutMatch::Constant(_) | CutMatch::Leaf(_))
        ));
        return true;
    }
    let expected = reachable.contains(&(needed.inputs(), rows(&needed)));
    assert_eq!(found.is_some(), expected, "{cut:?}");
    let Some(found) = found else { return false };
    let CutMatch::Gates(found) = found else {
        panic!("{cut:?}: {found:?}");
    };
    for gate in found.gates() {
        let (inputs, output_inverted) = found.connect(gate);
        assert_eq!(inputs.len(), gate.inputs.len());
        for row in 0..1_usize << cut.leaves().len() {
            let pins = inputs.iter().enumerate().fold(0, |pins, (pin, lit)| {
                let leaf = cut.leaves().iter().position(|l| *l == lit.var());
                let value = row >> leaf.expect("a leaf") & 1 == 1;
                pins | usize::from(value != lit.is_inverted()) << pin
            });
            let output = gate.function.row(pins) != output_inverted;
            assert_eq!(output, function.row(row), "{} for {cut:?}", gate.cell);
        }
    }
    true
}

#[test]
fn a_cut_is_matched_if_a_cell_can_compute_it() {
    let (Some(dir), Some(files_of)) = (liberty_files(), benchmarks()) else {
        return;
    };
    let ctx = &mut Context::new();
    pliron_circt::register_all(ctx);
    let abc = Abc {
        program: "abc".into(),
        liberty: dir.join(CORNER),
    };
    let library = library(ctx, &abc);
    let start = Instant::now();
    let set = GateSet::new(ctx, &library);
    let time = start.elapsed();
    let reachable = reachable(&set);
    let classes = set.class_count();
    println!(
        "{classes} classes with {} functions, in {time:?}",
        reachable.len()
    );

    // Whether each function has a cell. Each is checked once, with the leaves of the
    // first cut that has it.
    let mut functions: HashMap<TruthTable, bool> = HashMap::new();
    for suite in ["iscas85", "epfl"] {
        for circuit in files(&files_of.join(suite)) {
            let view = AigView::new(&circuit.aig).expect("a graph");
            let sets = CutSets::new(&view, CutLimits::default(), deepest_first(&view));
            let (mut cuts, mut matched, mut time) = (0_usize, 0_usize, Duration::ZERO);
            for var in view.ands() {
                let start = Instant::now();
                let found = sets.of(var).iter().filter(|c| set.match_cut(c).is_some());
                matched += found.count();
                time += start.elapsed();
                cuts += sets.of(var).len();
                for cut in sets.of(var) {
                    let function = cut.function().expect("a function");
                    let entry = functions.entry(function);
                    entry.or_insert_with(|| check(&set, &reachable, cut));
                }
            }
            let part = 100.0 * matched as f64 / cuts as f64;
            let each = time.as_secs_f64() * 1e6 / cuts as f64;
            let name = circuit.name;
            println!("{name}: {matched} of {cuts} cuts matched ({part:.0}%), {each:.2} µs each");
        }
    }
    let with_cell = functions.values().filter(|m| **m).count();
    println!(
        "{} different functions, {with_cell} with a cell",
        functions.len()
    );
    assert!(with_cell > 0 && with_cell < functions.len());
}
