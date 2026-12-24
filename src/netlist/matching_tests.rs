//! Tests of matching on small graphs. `tools/irsim/tests/matching.rs` matches the cuts
//! of real circuits.

#![allow(clippy::arithmetic_side_effects)]

use super::*;
use crate::{
    synth::{Aig, AigLit, AigView, Cut, CutLimits, CutSets},
    test_support::context,
};

/// A library with an inverter, a NAND and an AND-OR-invert cell.
fn library() -> GateSet {
    let cell = |name, area, pins, function| {
        format!(
            "cell ({name}) {{ area : {area}; pin ({pins}) {{ direction : input; }}
             pin (y) {{ direction : output; function : \"{function}\"; }} }}\n"
        )
    };
    let cells = [
        cell("inv", 1, "a", "!a"),
        cell("nand2", 2, "a, b", "!(a & b)"),
        cell("aoi21", 3, "a, b, c", "!((a & b) | c)"),
    ];
    let ctx = &mut context();
    let text = format!("library (l) {{ {} }}", cells.concat());
    let liberty = read_liberty(ctx, "l".try_into().unwrap(), &text).unwrap();
    GateSet::new(ctx, &liberty.library)
}

fn lit(var: u32) -> AigLit {
    AigLit::new(var).unwrap()
}

/// The cuts of the last AND.
fn cuts(inputs: usize, ands: &[[AigLit; 2]]) -> Vec<Cut> {
    let aig = Aig {
        inputs: vec![None; inputs],
        ands: ands.to_vec(),
        ..Aig::default()
    };
    let view = AigView::new(&aig).unwrap();
    let sets = CutSets::new(&view, CutLimits::default(), |_, _| {});
    sets.of(u32::try_from(inputs + ands.len()).unwrap())
        .to_vec()
}

/// The match of the cut with these leaves.
fn find<'a>(set: &'a GateSet, cuts: &[Cut], leaves: &[u32]) -> Option<CutMatch<'a>> {
    let cut = cuts.iter().find(|c| c.leaves() == leaves).unwrap();
    set.match_cut(cut)
}

#[test]
fn a_cut_finds_a_cell_and_its_connection() {
    let set = library();
    // !(!(1 & 2) & !3), inverted: 5 = !(1 & 2) & !3.
    let cuts = cuts(3, &[[lit(2), lit(1)], [!lit(4), !lit(3)]]);
    let Some(CutMatch::Gates(found)) = find(&set, &cuts, &[1, 2, 3]) else {
        panic!("no cell");
    };
    let [gate] = found.gates() else { panic!() };
    assert_eq!(gate.cell, "aoi21");
    let (mut inputs, inverted) = found.connect(gate);
    // The first two inputs can be exchanged.
    inputs[..2].sort();
    assert_eq!(
        (inputs.as_slice(), inverted),
        (&[lit(1), lit(2), lit(3)][..], false)
    );

    let Some(CutMatch::Gates(found)) = find(&set, &cuts, &[3, 4]) else {
        panic!("no cell");
    };
    let (mut inputs, inverted) = found.connect(&found.gates()[0]);
    inputs.sort();
    assert_eq!(found.gates()[0].cell, "nand2");
    assert_eq!(
        (inputs.as_slice(), inverted),
        (&[!lit(3), !lit(4)][..], true)
    );
}

#[test]
fn a_function_without_a_cell_is_not_matched() {
    // 1 xor 2, as !(1 & 2) & !(!1 & !2).
    let ands = [[lit(2), lit(1)], [!lit(2), !lit(1)], [!lit(4), !lit(3)]];
    assert_eq!(find(&library(), &cuts(2, &ands), &[1, 2]), None);
}

#[test]
fn a_node_can_be_a_leaf_or_a_constant() {
    let set = library();
    // 4 = 1 & (1 & 2), which is 1 & 2: the leaf 3 alone is enough.
    let redundant = cuts(2, &[[lit(2), lit(1)], [lit(3), lit(1)]]);
    let Some(CutMatch::Gates(found)) = find(&set, &redundant, &[1, 2]) else {
        panic!("no cell");
    };
    assert_eq!(
        (found.gates()[0].cell.as_str(), found.leaves()),
        ("nand2", &[1, 2][..])
    );
    assert_eq!(find(&set, &redundant, &[4]), Some(CutMatch::Leaf(lit(4))));
    // 4 = !(1 & 2) & 1 & 2 is always 0.
    let zero = cuts(2, &[[lit(2), lit(1)], [!lit(3), lit(1)], [lit(4), lit(2)]]);
    assert_eq!(find(&set, &zero, &[1, 2]), Some(CutMatch::Constant(false)));
    // 5 = !(1 & 2) & !(1 & !2) is !1.
    let ands = [[lit(2), lit(1)], [!lit(2), lit(1)], [!lit(4), !lit(3)]];
    assert_eq!(
        find(&set, &cuts(2, &ands), &[1, 2]),
        Some(CutMatch::Leaf(!lit(1)))
    );
}
