//! Networks of single bits for the arithmetic, shift and comparison ops of
//! `comb`.
//!
//! These functions mix bits of different positions, so they are built on
//! `i1` nodes. An operand is split with `comb.extract`, and a result is put
//! together with `comb.concat`. Words are slices of [`Bit`]s, lowest first.

use awint::bw;
use pliron::{
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    result::Result,
    r#type::TypeHandle,
    utils::apint::APInt,
    value::Value,
    verify_error,
};

use super::{builder::Builder, ops::AndInvOp};
use crate::{
    comb::{ConcatOp, ICmpPredicate, eval::get_constant_value},
    hw::ConstantOp,
};

/// How to build the adders in `add`, `sub`, `neg`, comparisons, division and
/// the last step of a Wallace tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Adder {
    /// A chain of full adders: the fewest nodes, and a depth that grows with
    /// the width.
    #[default]
    RippleCarry,
    /// A parallel-prefix tree: the smallest depth, for many more nodes.
    KoggeStone,
}

/// How to build multipliers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Multiplier {
    /// Add one shifted row at a time.
    #[default]
    Array,
    /// Reduce the rows to two with a tree of full adders, then add those with
    /// the chosen [`Adder`].
    Wallace,
}

/// Choices of [`lower_comb`](super::lower_comb). They change the structure
/// and cost of the result, never its function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LowerOptions {
    pub adder: Adder,
    pub multiplier: Multiplier,
}

/// One bit: a constant, or a value that may be inverted. Working on literals
/// keeps inversions on edges, and constants are folded as nodes are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bit {
    Const(bool),
    Lit(Value, bool),
}

impl Bit {
    fn not(self) -> Self {
        match self {
            Bit::Const(c) => Bit::Const(!c),
            Bit::Lit(v, inverted) => Bit::Lit(v, !inverted),
        }
    }
}

const ZERO: Bit = Bit::Const(false);
const ONE: Bit = Bit::Const(true);

fn invert(word: &[Bit]) -> Vec<Bit> {
    word.iter().map(|b| b.not()).collect()
}

/// Words and gates.
impl Builder<'_> {
    fn i1(&self) -> TypeHandle {
        IntegerType::get(self.ctx, 1, Signedness::Signless).into()
    }

    /// Split a value into bits. A constant gives constant bits.
    pub(super) fn split(&mut self, v: Value) -> Result<Vec<Bit>> {
        if let Some(c) = get_constant_value(self.ctx, v) {
            let mut bytes = vec![0u8; c.bw().div_ceil(8)];
            c.to_u8_slice(&mut bytes);
            let bits = bytes.iter().flat_map(|b| (0..8).map(move |i| b >> i & 1));
            return Ok(bits.take(c.bw()).map(|b| Bit::Const(b == 1)).collect());
        }
        let bits = self.bits(&[v])?;
        Ok(bits.into_iter().map(|b| Bit::Lit(b, false)).collect())
    }

    /// Join bits into a value.
    pub(super) fn join(&mut self, word: &[Bit]) -> Result<Value> {
        let bits: Vec<Value> = word.iter().rev().map(|b| self.value(*b)).collect();
        if let [bit] = bits[..] {
            return Ok(bit);
        }
        let width = u32::try_from(bits.len())
            .map_err(|_| verify_error!(self.loc.clone(), "the result is too wide"))?;
        let ty = IntegerType::get(self.ctx, width, Signedness::Signless).into();
        let concat = ConcatOp::new(self.ctx, bits, ty);
        Ok(self.insert(&concat))
    }

    fn value(&mut self, bit: Bit) -> Value {
        match bit {
            Bit::Lit(v, false) => v,
            Bit::Lit(v, true) => {
                let inverter = AndInvOp::inverter(self.ctx, v);
                self.insert(&inverter)
            }
            Bit::Const(c) => {
                let ty = IntegerType::get(self.ctx, 1, Signedness::Signless);
                let value = APInt::from_u32(u32::from(c), bw(1));
                let constant = ConstantOp::new(self.ctx, IntegerAttr::new(ty, value));
                self.insert(&constant)
            }
        }
    }

    fn and2(&mut self, a: Bit, b: Bit) -> Bit {
        match (a, b) {
            (ZERO, _) | (_, ZERO) => ZERO,
            (ONE, x) | (x, ONE) => x,
            _ if a == b => a,
            _ if a == b.not() => ZERO,
            (Bit::Lit(x, i), Bit::Lit(y, j)) => {
                let ty = self.i1();
                Bit::Lit(self.and(&[(x, i), (y, j)], ty), false)
            }
        }
    }

    fn or2(&mut self, a: Bit, b: Bit) -> Bit {
        self.and2(a.not(), b.not()).not()
    }

    fn xor_bit(&mut self, a: Bit, b: Bit) -> Bit {
        match (a, b) {
            (Bit::Const(c), x) | (x, Bit::Const(c)) => {
                if c {
                    x.not()
                } else {
                    x
                }
            }
            _ => {
                let both = self.and2(a, b);
                let neither = self.and2(a.not(), b.not());
                self.and2(both.not(), neither.not())
            }
        }
    }
}

/// Adders.
impl Builder<'_> {
    /// The carry into every position of a sum, then the carry out. `pg` holds
    /// for each position whether it propagates and whether it generates a
    /// carry.
    fn carries(&mut self, pg: &[(Bit, Bit)], carry_in: Bit) -> Vec<Bit> {
        match self.options.adder {
            Adder::RippleCarry => {
                let mut carry = carry_in;
                let mut carries = vec![carry];
                for (p, g) in pg {
                    let through = self.and2(*p, carry);
                    carry = self.or2(*g, through);
                    carries.push(carry);
                }
                carries
            }
            Adder::KoggeStone => {
                // `(p, g)` of position i covers positions `i - distance + 1`
                // to i. The carry in is part of position 0.
                let mut pg = pg.to_vec();
                if let Some((p, g)) = pg.first_mut() {
                    let through = self.and2(*p, carry_in);
                    *g = self.or2(*g, through);
                    *p = ZERO;
                }
                let mut distance = 1usize;
                while distance < pg.len() {
                    let lower = pg.clone();
                    for ((p, g), (lower_p, lower_g)) in pg.iter_mut().skip(distance).zip(lower) {
                        let through = self.and2(*p, lower_g);
                        *g = self.or2(*g, through);
                        *p = self.and2(*p, lower_p);
                    }
                    distance = distance.saturating_mul(2);
                }
                std::iter::once(carry_in)
                    .chain(pg.into_iter().map(|(_, g)| g))
                    .collect()
            }
        }
    }

    fn propagate_generate(&mut self, a: &[Bit], b: &[Bit]) -> Vec<(Bit, Bit)> {
        a.iter()
            .zip(b)
            .map(|(a, b)| (self.xor_bit(*a, *b), self.and2(*a, *b)))
            .collect()
    }

    /// `a + b + carry_in`, modulo 2^width, and the carry out.
    pub(super) fn add(&mut self, a: &[Bit], b: &[Bit], carry_in: Bit) -> (Vec<Bit>, Bit) {
        let pg = self.propagate_generate(a, b);
        let mut carries = self.carries(&pg, carry_in);
        let carry_out = carries.pop().unwrap_or(carry_in);
        let sum = pg
            .iter()
            .zip(carries)
            .map(|((p, _), c)| self.xor_bit(*p, c))
            .collect();
        (sum, carry_out)
    }

    /// `a - b = a + ~b + 1`. The carry out is 1 if `a >= b`, unsigned.
    pub(super) fn sub(&mut self, a: &[Bit], b: &[Bit]) -> (Vec<Bit>, Bit) {
        self.add(a, &invert(b), ONE)
    }

    /// `-a = ~a + 1`
    pub(super) fn neg(&mut self, a: &[Bit]) -> Vec<Bit> {
        self.negate_if(ONE, a)
    }

    /// `if negate { -a } else { a }`, as `(a ^ negate) + negate`.
    fn negate_if(&mut self, negate: Bit, a: &[Bit]) -> Vec<Bit> {
        let flipped: Vec<Bit> = a.iter().map(|a| self.xor_bit(*a, negate)).collect();
        self.add(&flipped, &vec![ZERO; a.len()], negate).0
    }
}

/// Comparisons.
impl Builder<'_> {
    /// The AND of any number of bits, as one n-ary node.
    fn all_of(&mut self, bits: &[Bit]) -> Bit {
        let mut literals = Vec::new();
        for bit in bits {
            match bit {
                Bit::Const(false) => return ZERO,
                Bit::Const(true) => {}
                Bit::Lit(v, inverted) => literals.push((*v, *inverted)),
            }
        }
        match literals[..] {
            [] => ONE,
            [(v, inverted)] => Bit::Lit(v, inverted),
            _ => {
                let ty = self.i1();
                Bit::Lit(self.and(&literals, ty), false)
            }
        }
    }

    fn equal(&mut self, a: &[Bit], b: &[Bit]) -> Bit {
        let same: Vec<Bit> = a
            .iter()
            .zip(b)
            .map(|(a, b)| self.xor_bit(*a, *b).not())
            .collect();
        self.all_of(&same)
    }

    /// `a < b`, unsigned: the borrow of `a - b`.
    fn less(&mut self, a: &[Bit], b: &[Bit]) -> Bit {
        let pg = self.propagate_generate(a, &invert(b));
        let carry_out = self.carries(&pg, ONE).pop();
        carry_out.unwrap_or(ONE).not()
    }

    pub(super) fn compare(&mut self, predicate: ICmpPredicate, a: &[Bit], b: &[Bit]) -> Bit {
        // Flipping the sign bits maps the signed order to the unsigned one.
        let order = |word: &[Bit]| {
            let mut word = word.to_vec();
            if predicate.is_signed()
                && let Some(sign) = word.last_mut()
            {
                *sign = sign.not();
            }
            word
        };
        let (x, y) = (order(a), order(b));
        match predicate {
            ICmpPredicate::EQ => self.equal(a, b),
            ICmpPredicate::NE => self.equal(a, b).not(),
            ICmpPredicate::ULT | ICmpPredicate::SLT => self.less(&x, &y),
            ICmpPredicate::UGT | ICmpPredicate::SGT => self.less(&y, &x),
            ICmpPredicate::UGE | ICmpPredicate::SGE => self.less(&x, &y).not(),
            ICmpPredicate::ULE | ICmpPredicate::SLE => self.less(&y, &x).not(),
        }
    }
}

/// Shifts.
impl Builder<'_> {
    fn mux_bit(&mut self, c: Bit, t: Bit, f: Bit) -> Bit {
        if t == f {
            return t;
        }
        let t = self.and2(c, t);
        let f = self.and2(c.not(), f);
        self.or2(t, f)
    }

    fn mux_word(&mut self, c: Bit, t: &[Bit], f: &[Bit]) -> Vec<Bit> {
        t.iter()
            .zip(f)
            .map(|(t, f)| self.mux_bit(c, *t, *f))
            .collect()
    }

    /// Shift `word` by `amount`, which is unsigned, and shift `fill` in.
    /// One row of muxes for each amount bit that is worth less than the
    /// width. Any higher bit moves everything out, so the result is all
    /// `fill`.
    pub(super) fn shift(
        &mut self,
        word: &[Bit],
        amount: &[Bit],
        left: bool,
        fill: Bit,
    ) -> Vec<Bit> {
        let width = word.len();
        let mut word = word.to_vec();
        let mut in_range = Vec::new();
        for (i, bit) in amount.iter().enumerate() {
            let distance = u32::try_from(i)
                .ok()
                .and_then(|i| 1usize.checked_shl(i))
                .filter(|d| *d < width);
            let Some(distance) = distance else {
                in_range.push(bit.not());
                continue;
            };
            let filler = std::iter::repeat_n(fill, distance);
            let shifted: Vec<Bit> = if left {
                filler.chain(word.iter().copied()).take(width).collect()
            } else {
                word.iter().copied().skip(distance).chain(filler).collect()
            };
            word = self.mux_word(*bit, &shifted, &word);
        }
        let in_range = self.all_of(&in_range);
        self.mux_word(in_range, &word, &vec![fill; width])
    }
}

/// Multiplication.
impl Builder<'_> {
    /// The sum of three bits, and the carry.
    fn full_adder(&mut self, a: Bit, b: Bit, c: Bit) -> (Bit, Bit) {
        let p = self.xor_bit(a, b);
        let generate = self.and2(a, b);
        let through = self.and2(p, c);
        (self.xor_bit(p, c), self.or2(generate, through))
    }

    /// Reduce every column to at most two bits, without changing the sum
    /// modulo 2^width. Each round turns every three bits of a column into a
    /// sum bit there and a carry bit in the next column. Each full adder
    /// removes a bit, so this ends.
    fn reduce_columns(&mut self, mut columns: Vec<Vec<Bit>>) -> Vec<Vec<Bit>> {
        for column in &mut columns {
            column.retain(|b| *b != ZERO);
        }
        while columns.iter().any(|c| c.len() > 2) {
            let mut carries = Vec::new();
            for column in &mut columns {
                let mut next = std::mem::take(&mut carries);
                for bits in column.chunks(3) {
                    if let [a, b, c] = *bits {
                        let (sum, carry) = self.full_adder(a, b, c);
                        next.push(sum);
                        carries.push(carry);
                    } else {
                        next.extend(bits);
                    }
                }
                *column = next;
            }
        }
        columns
    }

    /// `a * b`, modulo 2^width.
    pub(super) fn mul(&mut self, a: &[Bit], b: &[Bit]) -> Vec<Bit> {
        // Row j is `a << j` if bit j of `b` is set. Higher bits are dropped.
        let rows: Vec<Vec<Bit>> = b
            .iter()
            .enumerate()
            .map(|(j, b)| {
                let shifted = std::iter::repeat_n(ZERO, j).chain(a.iter().copied());
                shifted.take(a.len()).map(|a| self.and2(a, *b)).collect()
            })
            .collect();
        match self.options.multiplier {
            Multiplier::Array => {
                let mut sum = vec![ZERO; a.len()];
                for row in rows {
                    sum = self.add(&sum, &row, ZERO).0;
                }
                sum
            }
            Multiplier::Wallace => {
                // The bits to add in each position.
                let columns = (0..a.len())
                    .map(|i| rows.iter().filter_map(|r| r.get(i).copied()).collect())
                    .collect();
                let columns = self.reduce_columns(columns);
                let row = |i: usize| -> Vec<Bit> {
                    let bit = |c: &Vec<Bit>| c.get(i).copied().unwrap_or(ZERO);
                    columns.iter().map(bit).collect()
                };
                self.add(&row(0), &row(1), ZERO).0
            }
        }
    }
}

/// Division.
impl Builder<'_> {
    /// Unsigned quotient and remainder, by restoring division: one trial
    /// subtraction for each quotient bit, from the highest down. If `b` is 0
    /// every subtraction succeeds, so the quotient is all ones.
    fn divide(&mut self, a: &[Bit], b: &[Bit]) -> (Vec<Bit>, Vec<Bit>) {
        let mut divisor = b.to_vec();
        divisor.push(ZERO);
        let mut remainder = vec![ZERO; b.len()];
        let mut quotient = Vec::new();
        for bit in a.iter().rev() {
            // One bit wider than the operands: up to `2 * b - 1`.
            let mut partial = vec![*bit];
            partial.append(&mut remainder);
            let (difference, fits) = self.sub(&partial, &divisor);
            remainder = self.mux_word(fits, &difference, &partial);
            // The top bit is 0 now, unless `b` is 0.
            remainder.pop();
            quotient.push(fits);
        }
        quotient.reverse();
        (quotient, remainder)
    }

    /// `word`, or all ones if `divisor` is 0. `comb` leaves division and
    /// remainder by zero undefined, and this is the value `synth` chooses.
    fn unless_zero(&mut self, divisor: &[Bit], word: &[Bit]) -> Vec<Bit> {
        let is_zero = self.all_of(&invert(divisor));
        word.iter().map(|b| self.or2(*b, is_zero)).collect()
    }

    pub(super) fn divu(&mut self, a: &[Bit], b: &[Bit]) -> Vec<Bit> {
        self.divide(a, b).0
    }

    pub(super) fn modu(&mut self, a: &[Bit], b: &[Bit]) -> Vec<Bit> {
        let remainder = self.divide(a, b).1;
        self.unless_zero(b, &remainder)
    }
}

/// Signed division: divide the magnitudes, then set the sign. The magnitude
/// of the most negative value is right when read as unsigned, so
/// `MIN / -1` wraps to `MIN`.
impl Builder<'_> {
    fn sign_magnitude(&mut self, word: &[Bit]) -> (Bit, Vec<Bit>) {
        let sign = word.last().copied().unwrap_or(ZERO);
        (sign, self.negate_if(sign, word))
    }

    /// Rounds toward zero.
    pub(super) fn divs(&mut self, a: &[Bit], b: &[Bit]) -> Vec<Bit> {
        let (a_sign, a_abs) = self.sign_magnitude(a);
        let (b_sign, b_abs) = self.sign_magnitude(b);
        let quotient = self.divide(&a_abs, &b_abs).0;
        let negative = self.xor_bit(a_sign, b_sign);
        let quotient = self.negate_if(negative, &quotient);
        self.unless_zero(b, &quotient)
    }

    /// The remainder has the sign of `a`.
    pub(super) fn mods(&mut self, a: &[Bit], b: &[Bit]) -> Vec<Bit> {
        let (a_sign, a_abs) = self.sign_magnitude(a);
        let (_, b_abs) = self.sign_magnitude(b);
        let remainder = self.divide(&a_abs, &b_abs).1;
        let remainder = self.negate_if(a_sign, &remainder);
        self.unless_zero(b, &remainder)
    }
}
