//! Tests of cuts, against all the cuts of small graphs.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::BTreeSet;

use super::{
    Aig, AigLit, AigOutput, AigView, Cut, CutLimits, CutSets, deepest_first,
    truth_table_tests::Random,
};

const ALL: CutLimits = CutLimits {
    leaves: 6,
    cuts: usize::MAX,
    redundant: false,
};

/// A random graph, in which nodes often share operands.
fn graph(random: &mut Random, inputs: usize, ands: usize) -> Aig {
    let mut aig = Aig {
        inputs: vec![None; inputs],
        ..Aig::default()
    };
    while aig.ands.len() < ands {
        let vars = inputs + aig.ands.len() + 1;
        let near = vars.min(8);
        // Seldom the constant, which is variable 0.
        let mut pick = || vars - 1 - random.below(near);
        let (a, b) = (pick(), pick());
        if a == b {
            continue;
        }
        let mut lit = |var: usize| {
            let lit = AigLit::new(u32::try_from(var).unwrap()).unwrap();
            lit.invert_if(random.below(2) == 0)
        };
        aig.ands.push([lit(a.max(b)), lit(a.min(b))]);
    }
    let last = AigLit::new((inputs + ands) as u32).unwrap();
    aig.outputs.push(AigOutput {
        lit: last,
        name: None,
    });
    aig
}

/// The value of each variable when the inputs have the bits of `row`.
fn values(aig: &Aig, row: usize) -> Vec<bool> {
    let mut values = vec![false];
    values.extend((0..aig.inputs.len()).map(|i| row >> i & 1 == 1));
    for [a, b] in &aig.ands {
        let value = |lit: &AigLit| values[lit.var() as usize] != lit.is_inverted();
        values.push(value(a) && value(b));
    }
    values
}

/// Whether every path from the inputs to `var` meets a leaf.
fn is_cut(view: &AigView, var: u32, leaves: &[u32]) -> bool {
    if var == 0 || leaves.contains(&var) {
        return true;
    }
    let fanins = view.fanins(var);
    fanins.is_some_and(|f| f.iter().all(|lit| is_cut(view, lit.var(), leaves)))
}

/// All cuts of `var` with at most `most` leaves, of which no leaf can be left out:
/// tries every set of lower variables.
fn all_cuts(view: &AigView, var: u32, most: usize) -> BTreeSet<Vec<u32>> {
    let sets = (0..1_u32 << (var - 1)).filter(|set| set.count_ones() as usize <= most);
    let sets = sets.map(|set| (1..var).filter(|v| set >> (v - 1) & 1 == 1).collect());
    let minimal = |leaves: &Vec<u32>| {
        let without = |i: usize| [&leaves[..i], &leaves[i + 1..]].concat();
        is_cut(view, var, leaves) && !(0..leaves.len()).any(|i| is_cut(view, var, &without(i)))
    };
    let mut found: BTreeSet<Vec<u32>> = sets.filter(minimal).collect();
    found.insert(vec![var]);
    found
}

#[test]
fn without_a_limit_every_cut_is_found() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for round in 0..60 {
        let aig = graph(&mut random, 2 + round % 5, 9);
        let view = AigView::new(&aig).unwrap();
        for leaves in 2..=6 {
            let limits = CutLimits { leaves, ..ALL };
            let sets = CutSets::new(&view, limits, |_, _| {});
            for var in view.ands() {
                let cuts = sets.of(var).iter().map(|c| c.leaves().to_vec());
                let list: Vec<Vec<u32>> = cuts.collect();
                let found: BTreeSet<Vec<u32>> = list.iter().cloned().collect();
                assert_eq!(found.len(), list.len(), "a cut comes twice");
                assert_eq!(found, all_cuts(&view, var, leaves), "{aig:?}, {var}");
            }
        }
    }
}

/// The function gives the value of the node for every value of the inputs.
fn check_functions(aig: &Aig, view: &AigView, sets: &CutSets) {
    for row in 0..1_usize << aig.inputs.len() {
        let values = values(aig, row);
        for var in 0..values.len() {
            for cut in sets.of(var as u32) {
                let leaves = cut.leaves().iter().enumerate();
                let at = leaves.fold(0, |at, (i, l)| at | usize::from(values[*l as usize]) << i);
                assert_eq!(
                    cut.function().unwrap().row(at),
                    values[var],
                    "{var} {cut:?}"
                );
            }
        }
    }
    assert!(view.ands().all(|var| !sets.of(var).is_empty()));
}

#[test]
fn a_cut_has_the_function_of_its_node() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for round in 0..30 {
        let aig = graph(&mut random, 3 + round % 4, 25);
        let view = AigView::new(&aig).unwrap();
        let redundant = CutLimits {
            redundant: true,
            ..CutLimits::default()
        };
        for limits in [
            CutLimits::default(),
            CutLimits { cuts: 100, ..ALL },
            redundant,
        ] {
            let sets = CutSets::new(&view, limits, deepest_first(&view));
            check_functions(&aig, &view, &sets);
        }
    }
}

#[test]
fn a_limit_keeps_the_cuts_that_come_first() {
    let mut random = Random(77);
    let aig = graph(&mut random, 6, 40);
    let view = AigView::new(&aig).unwrap();
    let limits = CutLimits {
        leaves: 5,
        cuts: 3,
        redundant: false,
    };
    let mut offered: Vec<Vec<Cut>> = vec![];
    let mut order = deepest_first(&view);
    let sets = CutSets::new(&view, limits, |var, cuts| {
        order(var, cuts);
        offered.push(cuts.to_vec());
    });
    assert!(offered.iter().any(|cuts| cuts.len() > 3));
    for (var, offered) in view.ands().zip(&offered) {
        let (own, best) = sets.of(var).split_last().unwrap();
        assert_eq!(own.leaves(), [var]);
        assert_eq!(best, &offered[..offered.len().min(3)]);
        assert!(best.iter().all(|c| c.leaves().len() <= 5));
    }
}

#[test]
fn inputs_and_the_constant_have_one_cut() {
    let lit = |var| AigLit::new(var).unwrap();
    let aig = Aig {
        inputs: vec![None, None],
        // The AND of input 1 with the constant 1.
        ands: vec![[lit(1), AigLit::TRUE]],
        ..Aig::default()
    };
    let view = AigView::new(&aig).unwrap();
    let sets = CutSets::new(&view, CutLimits::default(), |_, _| {});
    let leaves = |var| -> Vec<&[u32]> { sets.of(var).iter().map(Cut::leaves).collect() };
    assert_eq!(leaves(0), [&[] as &[u32]]);
    assert_eq!(leaves(2), [[2]]);
    assert_eq!(leaves(3), [[1], [3]]);
    assert!(sets.of(4).is_empty());
    assert_eq!(sets.count(), 5);
    check_functions(&aig, &view, &sets);
}

/// The work for a node does not depend on the rest of the graph: the same graph
/// twice has the same cuts twice.
#[test]
fn the_number_of_cuts_grows_with_the_graph() {
    let mut random = Random(5);
    let one = graph(&mut random, 8, 60);
    let count = |aig: &Aig| {
        let view = AigView::new(aig).unwrap();
        CutSets::new(&view, CutLimits::default(), deepest_first(&view)).count()
    };
    let mut two = one.clone();
    let shift = |lit: AigLit| match lit.var() {
        var @ 1..=8 => AigLit::new(var).unwrap().invert_if(lit.is_inverted()),
        var => AigLit::new(var + 60).unwrap().invert_if(lit.is_inverted()),
    };
    two.ands
        .extend(one.ands.iter().map(|[a, b]| [shift(*a), shift(*b)]));
    let ands = |total: usize| total - 9;
    assert_eq!(ands(count(&two)), 2 * ands(count(&one)));
    assert!(ands(count(&one)) <= 60 * (CutLimits::default().cuts + 1));
}

#[test]
fn a_cut_with_the_leaves_of_another_can_stay() {
    let lit = |var| AigLit::new(var).unwrap();
    // 5 = 1 ^ 2, and 3 = 1 & 2.
    let aig = Aig {
        inputs: vec![None, None],
        ands: vec![[lit(2), lit(1)], [!lit(2), !lit(1)], [!lit(4), !lit(3)]],
        ..Aig::default()
    };
    let view = AigView::new(&aig).unwrap();
    let find = |redundant| {
        let sets = CutSets::new(&view, CutLimits { redundant, ..ALL }, |_, _| {});
        check_functions(&aig, &view, &sets);
        let mut cuts: Vec<Vec<u32>> = sets.of(5).iter().map(|c| c.leaves().to_vec()).collect();
        cuts.sort();
        cuts
    };
    assert_eq!(find(false), [vec![1, 2], vec![3, 4], vec![5]]);
    let all = [
        vec![1, 2],
        vec![1, 2, 3],
        vec![1, 2, 4],
        vec![3, 4],
        vec![5],
    ];
    assert_eq!(find(true), all);
}
