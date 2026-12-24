//! Tests of NPN classes.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashSet;

use super::{Connection, NpnClass, TruthTable, truth_table_tests::Random};

/// The numbers of classes are known: OEIS A000370.
#[test]
fn the_classes_are_counted_right() {
    for (inputs, classes) in [(0, 1), (1, 2), (2, 4), (3, 14), (4, 222)] {
        let all = 0..1_u64 << (1 << inputs);
        let found: HashSet<NpnClass> = all
            .map(|bits| NpnClass::of(&TruthTable::from_bits(inputs, bits).unwrap()))
            .map(|found| found.unwrap().0)
            .collect();
        assert_eq!(found.len(), classes, "{inputs} inputs");
    }
}

/// Connect `gate` as said, and return the function that comes out.
pub(crate) fn connected(gate: &TruthTable, to: usize, connection: &Connection) -> TruthTable {
    let rows = (0..1_usize << to).map(|row| {
        let pins = connection.inputs.iter().enumerate();
        let pins = pins.fold(0, |pins, (pin, (from, inverted))| {
            pins | (row >> from & 1 ^ usize::from(*inverted)) << pin
        });
        u64::from(gate.row(pins) != connection.output_inverted) << row
    });
    TruthTable::from_bits(to, rows.sum()).unwrap()
}

/// Two functions of a class have the same representative, and one can be
/// connected to compute the other.
#[test]
fn functions_of_a_class_find_each_other() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for inputs in 1..=6 {
        for _ in 0..12 {
            let f = TruthTable::from_bits(inputs, random.next()).unwrap();
            let mut g = f.clone();
            for _ in 0..12 {
                g = g.swap(random.below(inputs), random.below(inputs));
                g = g.flip(random.below(inputs));
                g = if random.below(2) == 0 { !&g } else { g };
            }
            let ((class, of_f), (other, of_g)) =
                (NpnClass::of(&f).unwrap(), NpnClass::of(&g).unwrap());
            assert_eq!(class, other);
            assert_eq!(connected(&g, inputs, &of_f.connect(&of_g)), f);
            let (_, own) = NpnClass::of(&class.function().unwrap()).unwrap();
            let least = class.function().unwrap();
            assert_eq!(connected(&f, inputs, &own.connect(&of_f)), least);
        }
    }
    assert!(NpnClass::of(&TruthTable::constant(7, true).unwrap()).is_none());
}

/// Every function of a class is a member, with the right way to connect it.
#[test]
fn a_class_knows_its_members() {
    for inputs in 1..=3 {
        let all: Vec<TruthTable> = (0..1_u64 << (1 << inputs))
            .map(|bits| TruthTable::from_bits(inputs, bits).unwrap())
            .collect();
        for f in &all {
            let (class, of_f) = NpnClass::of(f).unwrap();
            let mut members = HashSet::new();
            class.members(|word, transform| {
                let g = TruthTable::from_bits(inputs, word).unwrap();
                assert_eq!(connected(f, inputs, &transform.connect(&of_f)), g);
                members.insert(word);
            });
            let expected = all.iter().filter(|g| NpnClass::of(g).unwrap().0 == class);
            let expected: HashSet<u64> = expected.map(|g| g.as_word().unwrap()).collect();
            assert_eq!(members, expected);
        }
    }
}
