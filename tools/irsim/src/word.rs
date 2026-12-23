//! Values with don't-care tracking.
//!
//! The IR is 2-state, but some of its values are unspecified: state before
//! its first write, a division by zero, an out-of-range memory read, or a
//! constant marked `x_assumed`. The simulator picks a concrete value for each
//! and records which bits came from such a choice. Another simulator may
//! choose differently, so those bits must not be compared.
//!
//! The tracking is conservative: a bit reported as known does not depend on
//! any choice. A bit reported as unknown may in fact be determined.

use pliron::utils::apint::APInt;
use pliron_circt::comb::{CombFn, EvalError, ICmpPredicate};
use std::num::NonZero;

/// A bit vector, and the set of its bits that depend on a don't-care.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    bits: APInt,
    /// Unknown bits. `None` when every bit is known (the common case); never
    /// `Some(0)`.
    unknown: Option<APInt>,
}

/// `w` as a nonzero width. The IR verifiers reject zero-width values.
fn nz(w: usize) -> NonZero<usize> {
    NonZero::new(w).expect("zero-width value")
}

fn zero(w: usize) -> APInt {
    APInt::zero(nz(w))
}

fn ones(w: usize) -> APInt {
    APInt::umax(nz(w))
}

fn invert(v: &APInt) -> APInt {
    v.xor(&ones(v.bw()))
}

impl Word {
    /// A fully known value.
    pub fn known(bits: APInt) -> Self {
        Word {
            bits,
            unknown: None,
        }
    }

    /// `bits`, of which those set in `unknown` depend on a don't-care.
    pub fn with_unknown(bits: APInt, unknown: APInt) -> Self {
        debug_assert_eq!(bits.bw(), unknown.bw());
        Word {
            bits,
            unknown: (!unknown.is_zero()).then_some(unknown),
        }
    }

    /// The value `bits`, chosen for something unspecified.
    pub fn dont_care(bits: APInt) -> Self {
        let u = ones(bits.bw());
        Word::with_unknown(bits, u)
    }

    /// An unspecified value of `w` bits. The simulator uses 0.
    pub fn undefined(w: usize) -> Self {
        Word::dont_care(zero(w))
    }

    pub fn width(&self) -> usize {
        self.bits.bw()
    }

    /// The concrete value, including the choices made for unknown bits.
    pub fn bits(&self) -> &APInt {
        &self.bits
    }

    /// The mask of unknown bits.
    pub fn unknown(&self) -> APInt {
        self.unknown.clone().unwrap_or_else(|| zero(self.width()))
    }

    pub fn is_known(&self) -> bool {
        self.unknown.is_none()
    }

    /// A 1-bit value as a boolean, or `None` if it is unknown.
    pub fn as_bool(&self) -> Option<bool> {
        self.is_known().then(|| !self.bits.is_zero())
    }

    /// The value as an index, or `None` if any bit is unknown. An index that
    /// does not fit in a `usize` becomes `usize::MAX`.
    pub fn as_index(&self) -> Option<usize> {
        if !self.is_known() {
            return None;
        }
        let w = self.width();
        let fits =
            w <= usize::BITS as usize || self.bits.ule(&APInt::from_usize(usize::MAX, nz(w)));
        Some(if fits {
            self.bits.to_usize()
        } else {
            usize::MAX
        })
    }

    /// The value when it is unspecified whether it is `self` or `other`.
    /// The concrete bits are those of `self`.
    pub fn merge(&self, other: &Word) -> Word {
        let differ = self.bits.xor(&other.bits);
        Word::with_unknown(
            self.bits.clone(),
            self.unknown().or(&other.unknown()).or(&differ),
        )
    }

    /// Whether every known bit equals the bit of `value`.
    pub fn agrees_with(&self, value: &APInt) -> bool {
        self.bits.xor(value).and(&invert(&self.unknown())).is_zero()
    }

    /// Apply a `comb` function.
    pub fn apply(f: CombFn, args: &[&Word]) -> Result<Word, EvalError> {
        let bits: Vec<&APInt> = args.iter().map(|a| &a.bits).collect();
        let bits = match f.apply(&bits) {
            Ok(b) => b,
            // Undefined, whatever the dividend. All ones is what `synth`
            // refines it to (issue 011).
            Err(EvalError::DivisionByZero | EvalError::RemainderByZero) => {
                return Ok(Word::dont_care(ones(args[0].width())));
            }
            Err(e) => return Err(e),
        };
        if args.iter().all(|a| a.is_known()) {
            return Ok(Word::known(bits));
        }
        let unknown = unknown_bits(f, args, &bits)?;
        Ok(Word::with_unknown(bits, unknown))
    }

    /// Apply `synth.and_inv` to operands and their inversion flags. The
    /// inverse of an unknown bit is unknown.
    pub fn and_inv(literals: &[(&Word, bool)]) -> Result<Word, EvalError> {
        // A strict AIG is made of these, thousands for each cycle.
        if !literals.is_empty() && literals.iter().all(|(w, _)| w.width() == 1) {
            return Ok(Word::and_inv_bits(literals));
        }
        Word::and_inv_words(literals)
    }

    /// [`Word::and_inv`] on 1-bit operands.
    fn and_inv_bits(literals: &[(&Word, bool)]) -> Word {
        let (mut value, mut unknown, mut decided) = (true, false, false);
        for (w, inverted) in literals {
            let bit = w.bits.is_zero() == *inverted;
            value &= bit;
            unknown |= !w.is_known();
            decided |= w.is_known() && !bit;
        }
        let bits = APInt::from_u8(u8::from(value), nz(1));
        if unknown && !decided {
            Word::dont_care(bits)
        } else {
            Word::known(bits)
        }
    }

    fn and_inv_words(literals: &[(&Word, bool)]) -> Result<Word, EvalError> {
        let values: Vec<Word> = literals
            .iter()
            .map(|(w, inverted)| match inverted {
                true => Word::with_unknown(invert(&w.bits), w.unknown()),
                false => (*w).clone(),
            })
            .collect();
        Word::apply(CombFn::And, &values.iter().collect::<Vec<_>>())
    }
}

/// The unknown bits of `f(args)`, whose concrete value is `bits`. Some
/// argument has an unknown bit.
fn unknown_bits(f: CombFn, args: &[&Word], bits: &APInt) -> Result<APInt, EvalError> {
    let w = bits.bw();
    // Bits known to be 1, and known to be 0.
    let one = |a: &Word| a.bits.and(&invert(&a.unknown()));
    let zero_bits = |a: &Word| invert(&a.bits).and(&invert(&a.unknown()));
    let any_unknown = || args.iter().fold(zero(w), |acc, a| acc.or(&a.unknown()));
    // A known 0 decides an AND, a known 1 decides an OR.
    let decided = |g: &dyn Fn(&Word) -> APInt| args.iter().fold(zero(w), |acc, a| acc.or(&g(a)));
    Ok(match f {
        CombFn::And => any_unknown().and(&invert(&decided(&zero_bits))),
        CombFn::Or => any_unknown().and(&invert(&decided(&one))),
        CombFn::Xor | CombFn::Not => any_unknown(),
        CombFn::Mux => {
            let (c, t, e) = (args[0], args[1], args[2]);
            match c.as_bool() {
                Some(true) => t.unknown(),
                Some(false) => e.unknown(),
                None => t.merge(e).unknown(),
            }
        }
        // These move bits without combining them, so the mask moves alike.
        CombFn::Concat | CombFn::Extract { .. } | CombFn::Replicate { .. } => {
            let masks: Vec<APInt> = args.iter().map(|a| a.unknown()).collect();
            f.apply(&masks.iter().collect::<Vec<_>>())?
        }
        CombFn::Shl | CombFn::ShrU | CombFn::ShrS if args[1].is_known() => {
            f.apply(&[&args[0].unknown(), &args[1].bits])?
        }
        CombFn::Any if !one(args[0]).is_zero() => zero(1),
        CombFn::All if !zero_bits(args[0]).is_zero() => zero(1),
        // Operands that differ in a known bit are different.
        CombFn::ICmp(ICmpPredicate::EQ | ICmpPredicate::NE)
            if !one(args[0])
                .and(&zero_bits(args[1]))
                .or(&zero_bits(args[0]).and(&one(args[1])))
                .is_zero() =>
        {
            zero(1)
        }
        // Any unknown input bit may change any output bit.
        _ => ones(w),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pliron_circt::synth::eval_and_inv;

    /// Every value a word of up to 3 bits with unknown bits can take.
    fn completions(w: &Word) -> Vec<APInt> {
        let (b, u) = (w.bits.to_u64(), w.unknown().to_u64());
        (0..8u64)
            .filter(|v| (v ^ b) & !u & 7 == 0)
            .map(|v| APInt::from_u64(v, nz(w.width())))
            .collect()
    }

    fn all_words(w: usize) -> Vec<Word> {
        let n = 1u64 << w;
        (0..n)
            .flat_map(|b| {
                (0..n).map(move |u| {
                    Word::with_unknown(APInt::from_u64(b, nz(w)), APInt::from_u64(u, nz(w)))
                })
            })
            .collect()
    }

    /// The soundness property: whatever the unknown inputs really are, the
    /// known output bits do not change.
    fn check(f: CombFn, args: &[&Word]) {
        let out = Word::apply(f, args).unwrap();
        let mut choices: Vec<Vec<APInt>> = vec![Vec::new()];
        for a in args {
            choices = choices
                .iter()
                .flat_map(|c| {
                    completions(a).into_iter().map(move |v| {
                        let mut c = c.clone();
                        c.push(v);
                        c
                    })
                })
                .collect();
        }
        for c in &choices {
            match f.apply(&c.iter().collect::<Vec<_>>()) {
                Ok(v) => assert!(out.agrees_with(&v), "{f:?} {args:?}: {out:?} but {v:?}"),
                Err(_) => assert_eq!(out.unknown(), ones(out.width()), "{f:?} {args:?}"),
            }
        }
    }

    #[test]
    fn known_bits_never_depend_on_unknown_inputs() {
        use CombFn::*;
        let words = all_words(3);
        for a in &words {
            for f in [Not, Neg, Any, All, Parity] {
                check(f, &[a]);
            }
            check(
                Extract {
                    low_bit: 1,
                    width: 2,
                },
                &[a],
            );
            check(Replicate { count: 2 }, &[a]);
            for b in &words {
                for f in [
                    Add, Sub, Mul, DivU, DivS, ModU, ModS, Shl, ShrU, ShrS, And, Or, Xor, Concat,
                ] {
                    check(f, &[a, b]);
                }
                for p in [
                    ICmpPredicate::EQ,
                    ICmpPredicate::NE,
                    ICmpPredicate::SLT,
                    ICmpPredicate::ULE,
                ] {
                    check(ICmp(p), &[a, b]);
                }
            }
        }
    }

    #[test]
    fn and_inv_inverts_operands_and_keeps_deciding_bits() {
        let words = all_words(2);
        for a in &words {
            for b in &words {
                for (i, j) in [(false, false), (false, true), (true, false), (true, true)] {
                    let out = Word::and_inv(&[(a, i), (b, j)]).unwrap();
                    for x in completions(a) {
                        for y in completions(b) {
                            let v = eval_and_inv(&[(&x, i), (&y, j)]).unwrap();
                            assert!(out.agrees_with(&v), "{a:?} {i} {b:?} {j}: {out:?}");
                        }
                    }
                }
            }
        }
        // An inverted 1 decides the AND, whatever the other operand is.
        let one = Word::known(APInt::from_u64(3, nz(2)));
        let out = Word::and_inv(&[(&one, true), (&Word::undefined(2), false)]).unwrap();
        assert!(out.is_known());
    }

    /// The shortcut for single bits gives what the general rule gives.
    #[test]
    fn and_inv_is_the_same_on_single_bits() {
        let literals: Vec<(Word, bool)> = all_words(1)
            .into_iter()
            .flat_map(|w| [(w.clone(), false), (w, true)])
            .collect();
        for a in &literals {
            for b in &literals {
                for c in &literals {
                    for n in 1..=3 {
                        let l: Vec<(&Word, bool)> =
                            [a, b, c].iter().take(n).map(|(w, i)| (w, *i)).collect();
                        assert_eq!(Word::and_inv_bits(&l), Word::and_inv_words(&l).unwrap());
                    }
                }
            }
        }
    }

    #[test]
    fn mux_known_bits_never_depend_on_unknown_inputs() {
        for c in &all_words(1) {
            for t in &all_words(2) {
                for e in &all_words(2) {
                    check(CombFn::Mux, &[c, t, e]);
                }
            }
        }
    }

    #[test]
    fn known_inputs_give_known_outputs_and_deciding_bits_are_used() {
        let k = |v| Word::known(APInt::from_u64(v, nz(3)));
        let x = Word::undefined(3);
        assert!(Word::apply(CombFn::And, &[&k(0), &x]).unwrap().is_known());
        assert!(Word::apply(CombFn::Or, &[&x, &k(7)]).unwrap().is_known());
        assert!(!Word::apply(CombFn::Add, &[&x, &k(0)]).unwrap().is_known());
        assert!(
            !Word::apply(CombFn::DivU, &[&k(3), &k(0)])
                .unwrap()
                .is_known()
        );
        assert!(Word::apply(CombFn::Add, &[&k(3), &k(6)]).unwrap() == k(1));
    }

    #[test]
    fn merge_keeps_only_the_bits_both_agree_on() {
        let k = |v| Word::known(APInt::from_u64(v, nz(3)));
        assert_eq!(k(0b101).merge(&k(0b100)).unknown().to_u64(), 0b001);
        assert!(k(5).merge(&k(5)).is_known());
    }

    #[test]
    fn index_saturates_instead_of_truncating() {
        let big = APInt::umax(nz(100));
        assert_eq!(Word::known(big).as_index(), Some(usize::MAX));
        assert_eq!(Word::undefined(4).as_index(), None);
    }
}
