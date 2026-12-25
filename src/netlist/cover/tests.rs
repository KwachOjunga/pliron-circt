//! Tests of the cover: each one computes the graph.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use super::*;
use crate::{
    netlist::read_liberty,
    synth::{AigOutput, truth_table_tests::Random},
    test_support::context,
};

const INV: (&str, u32, &str, &str) = ("inv", 1, "a", "!a");
const NAND: (&str, u32, &str, &str) = ("nand2", 2, "a, b", "!(a & b)");
const NOR: (&str, u32, &str, &str) = ("nor2", 2, "a, b", "!(a | b)");
const AND: (&str, u32, &str, &str) = ("and2", 3, "a, b", "a & b");
const XOR: (&str, u32, &str, &str) = ("xor2", 4, "a, b", "a ^ b");
const AOI: (&str, u32, &str, &str) = ("aoi21", 3, "a, b, c", "!((a & b) | c)");

fn gates(cells: &[(&str, u32, &str, &str)]) -> GateSet {
    let cells = cells.iter().map(|(name, area, pins, function)| {
        format!(
            "cell ({name}) {{ area : {area}; pin ({pins}) {{ direction : input; }}
             pin (y) {{ direction : output; function : \"{function}\"; }} }}\n"
        )
    });
    let ctx = &mut context();
    let text = format!("library (l) {{ {} }}", cells.collect::<String>());
    let liberty = read_liberty(ctx, "l".try_into().unwrap(), &text).unwrap();
    GateSet::new(ctx, &liberty.library)
}

fn lit(var: u32) -> AigLit {
    AigLit::new(var).unwrap()
}

fn aig(inputs: usize, ands: Vec<[AigLit; 2]>, outputs: &[AigLit]) -> Aig {
    let outputs = outputs.iter().map(|lit| AigOutput {
        lit: *lit,
        name: None,
    });
    Aig {
        inputs: vec![None; inputs],
        ands,
        outputs: outputs.collect(),
        ..Aig::default()
    }
}

/// The outputs of the graph, and those of the cover, for every value of the inputs.
fn check(aig: &Aig, cover: &Cover) {
    for row in 0..1_usize << aig.inputs.len() {
        let mut values = vec![false];
        values.extend((0..aig.inputs.len()).map(|i| row >> i & 1 == 1));
        let mut nets: HashMap<AigLit, bool> = HashMap::from([(AigLit::TRUE, true)]);
        for (var, value) in (0..).zip(&values) {
            nets.insert(lit(var), *value);
        }
        for [a, b] in &aig.ands {
            let value = |l: &AigLit| values[l.var() as usize] != l.is_inverted();
            values.push(value(a) && value(b));
        }
        for cell in &cover.cells {
            let pins = cell.inputs.iter().enumerate();
            // This fails if a net has no driver before the cell.
            let pins = pins.fold(0, |pins, (i, l)| pins | usize::from(nets[l]) << i);
            let old = nets.insert(cell.output, cell.gate.function.row(pins));
            assert_eq!(old, None, "two drivers");
        }
        for (output, net) in aig.outputs.iter().zip(&cover.outputs) {
            let expected = values[output.lit.var() as usize] != output.lit.is_inverted();
            assert_eq!(nets[net], expected, "{row}: {aig:?} {cover:?}");
        }
    }
}

fn names<'a>(cover: &'a Cover) -> Vec<&'a str> {
    let mut names: Vec<&str> = cover.cells.iter().map(|c| c.gate.cell.as_str()).collect();
    names.sort();
    names
}

fn cover<'a>(aig: &Aig, set: &'a GateSet) -> Cover<'a> {
    let cover = Cover::new(aig, set, CoverEffort::default()).unwrap();
    check(aig, &cover);
    cover
}

#[test]
fn one_cell_takes_the_place_of_many_nodes() {
    let set = gates(&[INV, NAND, NOR, AND, XOR, AOI]);
    // !((1 & 2) | 3)
    let g = aig(3, vec![[lit(2), lit(1)], [!lit(4), !lit(3)]], &[lit(5)]);
    assert_eq!(names(&cover(&g, &set)), ["aoi21"]);
    // 1 ^ 2
    let ands = vec![[lit(2), lit(1)], [!lit(2), !lit(1)], [!lit(4), !lit(3)]];
    let g = aig(2, ands, &[lit(5)]);
    assert_eq!(names(&cover(&g, &set)), ["xor2"]);
}

#[test]
fn a_node_can_be_there_in_both_polarities() {
    let set = gates(&[INV, NAND, NOR, AND]);
    let g = aig(2, vec![[lit(2), lit(1)]], &[lit(3), !lit(3)]);
    // An inverter is cheaper than a second gate.
    assert_eq!(names(&cover(&g, &set)), ["inv", "nand2"]);
    // Both polarities of the inputs are there, so that a NOR is cheaper than an
    // inverter after a NAND.
    let ands = vec![[!lit(2), !lit(1)]];
    let g = aig(2, ands, &[lit(3)]);
    assert_eq!(names(&cover(&g, &set)), ["nor2"]);
}

#[test]
fn an_output_can_need_no_cell() {
    let set = gates(&[INV, NAND]);
    // 4 = 1 & !(1 & !2 ...) is redundant: 3 = 1 & 2, 4 = !3 & 1 & 2 = 0.
    let ands = vec![[lit(2), lit(1)], [!lit(3), lit(1)], [lit(4), lit(2)]];
    let g = aig(2, ands, &[lit(5), !lit(5), lit(1), AigLit::TRUE]);
    let found = cover(&g, &set);
    assert!(found.cells.is_empty());
    let expected = [AigLit::FALSE, AigLit::TRUE, lit(1), AigLit::TRUE];
    assert_eq!(found.outputs, expected);
}

#[test]
fn a_library_must_have_an_inverter_and_a_gate() {
    let g = aig(2, vec![[lit(2), lit(1)]], &[lit(3)]);
    let error = |set: &GateSet| Cover::new(&g, set, CoverEffort::default()).unwrap_err();
    assert_eq!(error(&gates(&[NAND])), CoverError::NoInverter);
    assert_eq!(error(&gates(&[INV, XOR])), CoverError::NoCell(3));
}

/// A random graph, in which nodes often share operands.
fn random_graph(random: &mut Random, inputs: usize, ands: usize) -> Aig {
    let mut list = vec![];
    while list.len() < ands {
        let vars = inputs + list.len() + 1;
        let mut pick = || vars - 1 - random.below(vars.min(9));
        let (a, b) = (pick(), pick());
        if a == b {
            continue;
        }
        let mut operand = |var: usize| lit(var as u32).invert_if(random.below(2) == 0);
        list.push([operand(a.max(b)), operand(a.min(b))]);
    }
    let last = (inputs + ands) as u32;
    aig(inputs, list, &[lit(last), !lit(last - 1), lit(last - 3)])
}

#[test]
fn a_cover_computes_the_graph() {
    let sets = [gates(&[INV, NAND]), gates(&[INV, NAND, NOR, AND, XOR, AOI])];
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for round in 0..60 {
        let g = random_graph(&mut random, 3 + round % 4, 10 + round % 40);
        for set in &sets {
            let area = |flow_rounds, exact_rounds| {
                let effort = CoverEffort {
                    flow_rounds,
                    exact_rounds,
                    ..CoverEffort::default()
                };
                let cover = Cover::new(&g, set, effort).unwrap();
                check(&g, &cover);
                cover.area()
            };
            // Exact area never makes it larger.
            let areas = [area(2, 0), area(2, 1), area(2, 2), area(2, 3)];
            assert!(areas.is_sorted_by(|a, b| a >= b), "{areas:?}");
        }
    }
}

/// A delay for each input of each gate. The first input of a gate is the slowest.
fn delays(set: &GateSet) -> GateDelays {
    let gates = set.gates().map(|gate| {
        let of_input = |i: usize| {
            let base = gate.area / 10.0 + 0.3 / (i + 1) as f64;
            let (rise, fall) = (base, base + 0.05);
            let never = f64::NEG_INFINITY;
            match gate.cell.as_str() {
                "and2" => [[rise, never], [never, fall]],
                "xor2" => [[rise, fall], [rise, fall]],
                _ => [[never, fall], [rise, never]],
            }
        };
        let pins = (0..gate.inputs.len()).map(of_input).collect();
        ((gate.cell.clone(), gate.output), pins)
    });
    GateDelays {
        gates: gates.collect(),
    }
}

/// The time of the last output, one cell after the other.
fn last(aig: &Aig, cover: &Cover, timing: &CoverTiming) -> f64 {
    let mut times: HashMap<AigLit, [f64; 2]> =
        HashMap::from([(AigLit::FALSE, [0.0; 2]), (AigLit::TRUE, [0.0; 2])]);
    for i in 0..aig.inputs.len() {
        let time = timing.arrivals.get(i).copied().unwrap_or(0.0);
        times.insert(lit(i as u32 + 1), [time; 2]);
    }
    for cell in &cover.cells {
        let mut output = [f64::NEG_INFINITY; 2];
        for (i, input) in cell.inputs.iter().enumerate() {
            let delay = timing.delays.delay(cell.gate, i).unwrap();
            for (from, row) in delay.iter().enumerate() {
                for (to, delay) in row.iter().enumerate() {
                    output[to] = output[to].max(times[input][from] + delay);
                }
            }
        }
        times.insert(cell.output, output);
    }
    let ends = cover.outputs.iter().enumerate().map(|(i, lit)| {
        let margin = timing.margins.get(i).copied().unwrap_or(0.0);
        times[lit][0].max(times[lit][1]) + margin
    });
    ends.fold(0.0, f64::max)
}

#[test]
fn a_cover_is_as_fast_as_it_says() {
    let set = gates(&[INV, NAND, NOR, AND, XOR, AOI]);
    let delays = delays(&set);
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut areas = [0.0; 3];
    for round in 0..60 {
        let g = random_graph(&mut random, 3 + round % 4, 10 + round % 40);
        let arrivals = (0..round % 5).map(|i| i as f64 / 4.0).collect();
        let mut timing = CoverTiming {
            arrivals,
            margins: vec![0.0, 0.7],
            ..CoverTiming::fastest(&delays)
        };
        let find = |timing: &CoverTiming, rounds| {
            let effort = CoverEffort {
                flow_rounds: rounds,
                exact_rounds: rounds,
                ..CoverEffort::default()
            };
            let cover = Cover::with_timing(&g, &set, effort, timing).unwrap();
            check(&g, &cover);
            let delay = cover.delay.unwrap();
            assert!((delay - last(&g, &cover, timing)).abs() < 1e-6);
            (delay, cover.area())
        };
        let fastest = find(&timing, 0);
        // Less area, but not later.
        let recovered = find(&timing, 2);
        assert!(recovered.0 <= fastest.0 + 1e-6, "{fastest:?} {recovered:?}");
        // With more time, the target is kept.
        timing.target = Some(fastest.0 * 1.3);
        let relaxed = find(&timing, 2);
        assert!(relaxed.0 <= fastest.0 * 1.3 + 1e-6);
        // A target that cannot be reached is the same as none.
        timing.target = Some(fastest.0 / 2.0);
        assert_eq!(find(&timing, 2), recovered);
        for (sum, area) in areas.iter_mut().zip([fastest.1, recovered.1, relaxed.1]) {
            *sum += area;
        }
        // The area alone does not make it faster.
        let small = Cover::new(&g, &set, CoverEffort::default()).unwrap();
        assert!(last(&g, &small, &timing) >= fastest.0 - 1e-6);
        assert_eq!(small.delay, None);
    }
    assert!(areas.is_sorted_by(|a, b| a > b), "{areas:?}");
}

#[test]
fn the_latest_input_gets_the_fastest_pin() {
    let set = gates(&[INV, NAND]);
    let delays = delays(&set);
    let g = aig(2, vec![[lit(2), lit(1)]], &[!lit(3)]);
    for late in 0..2 {
        let mut timing = CoverTiming::fastest(&delays);
        timing.arrivals = vec![0.0; 2];
        timing.arrivals[late] = 1.0;
        let cover = Cover::with_timing(&g, &set, CoverEffort::default(), &timing).unwrap();
        // The second input is the faster one.
        assert_eq!(cover.cells[0].inputs[1], lit(late as u32 + 1));
    }
}
