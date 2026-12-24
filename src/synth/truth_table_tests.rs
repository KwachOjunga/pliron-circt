//! Tests of truth tables. Each operation is compared with its
//! meaning, row by row.

#![allow(clippy::arithmetic_side_effects)]

use super::{MAX_TABLE_INPUTS, TruthTable};

/// A small random generator (xorshift).
pub(crate) struct Random(pub(crate) u64);

impl Random {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub(crate) fn below(&mut self, limit: usize) -> usize {
        (self.next() >> 8) as usize % limit
    }

    /// A function made of random operations.
    fn table(&mut self, inputs: usize) -> TruthTable {
        let mut table = TruthTable::constant(inputs, false).unwrap();
        for _ in 0..3 * inputs {
            let other = TruthTable::variable(inputs, self.below(inputs)).unwrap();
            table = match self.below(4) {
                0 => table.and(&other).unwrap(),
                1 => table.or(&other).unwrap(),
                2 => table.xor(&other).unwrap(),
                _ => !&table,
            };
        }
        table
    }
}

fn swap_bits(row: usize, a: usize, b: usize) -> usize {
    let differ = (row >> a ^ row >> b) & 1;
    row ^ (differ << a | differ << b)
}

/// Check every operation on a function and a second one.
fn check(f: &TruthTable, g: &TruthTable) {
    let inputs = f.inputs();
    let rows = 0..1_usize << inputs;
    let (and, or, xor) = (f.and(g).unwrap(), f.or(g).unwrap(), f.xor(g).unwrap());
    let not = !f;
    for r in rows.clone() {
        assert_eq!(and.row(r), f.row(r) & g.row(r));
        assert_eq!(or.row(r), f.row(r) | g.row(r));
        assert_eq!(xor.row(r), f.row(r) ^ g.row(r));
        assert_eq!(not.row(r), !f.row(r));
    }
    for a in 0..inputs {
        let (flip, zero, one) = (f.flip(a), f.cofactor(a, false), f.cofactor(a, true));
        for r in rows.clone() {
            assert_eq!(flip.row(r), f.row(r ^ 1 << a), "flip {a}");
            assert_eq!(zero.row(r), f.row(r & !(1 << a)), "cofactor {a}");
            assert_eq!(one.row(r), f.row(r | 1 << a), "cofactor {a}");
        }
        let matters = rows.clone().any(|r| f.row(r) != f.row(r ^ 1 << a));
        assert_eq!(f.depends_on(a), matters);
        for b in 0..inputs {
            let swap = f.swap(a, b);
            let same = |r| swap.row(r) == f.row(swap_bits(r, a, b));
            assert!(rows.clone().all(same), "swap {a} {b}");
        }
    }
    let (small, support) = f.without_unused();
    assert_eq!(small.inputs(), support.len());
    for r in 0..1_usize << support.len() {
        let bits = support.iter().enumerate();
        let row = bits.fold(0, |row, (i, input)| row | (r >> i & 1) << input);
        assert_eq!(small.row(r), f.row(row));
    }
}

#[test]
fn a_variable_is_its_input() {
    for inputs in 0..=MAX_TABLE_INPUTS {
        for input in 0..inputs {
            let table = TruthTable::variable(inputs, input).unwrap();
            let mut rows = 0..1_usize << inputs;
            assert!(rows.all(|r| table.row(r) == (r >> input & 1 == 1)));
            assert_eq!(table.support(), [input]);
        }
        assert_eq!(TruthTable::variable(inputs, inputs), None);
    }
    assert_eq!(TruthTable::constant(MAX_TABLE_INPUTS + 1, true), None);
    assert_eq!(TruthTable::from_bits(7, 0), None);
}

#[test]
fn tables_of_different_sizes_do_not_mix() {
    let (a, b) = (TruthTable::constant(2, true), TruthTable::constant(3, true));
    assert_eq!(a.unwrap().and(&b.unwrap()), None);
}

#[test]
fn operations_are_right_for_every_function_of_three_inputs() {
    let table = |bits| TruthTable::from_bits(3, bits).unwrap();
    for bits in 0..256 {
        let f = table(bits);
        assert!((0..8).all(|r| f.row(r) == (bits >> r & 1 == 1)));
        check(&f, &table(bits.wrapping_mul(151) % 256));
    }
}

#[test]
fn operations_are_right_for_random_functions() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for inputs in 4..=9 {
        for _ in 0..20 {
            check(&random.table(inputs), &random.table(inputs));
        }
    }
    check(&random.table(12), &random.table(12));
}
