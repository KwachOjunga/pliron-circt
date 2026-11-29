//! Differential fuzzing of `comb` constant evaluation.
//!
//! Every evaluator in `comb::eval` is compared with an independent reference
//! model written with plain `u128`/`i128` arithmetic, for widths 1..=128.
//! This is the fuzzed form of `src/comb/eval_tests.rs`; it targets the class
//! of bug in audit findings C7 and C8 (folds that silently return the wrong
//! value).

#![no_main]

use core::num::NonZero;

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use pliron::utils::apint::APInt;
use pliron_circt::{comb::ICmpPredicate, fuzzing::eval::*};

#[derive(Arbitrary, Debug)]
enum Op {
    Add,
    Sub,
    Mul,
    DivU,
    DivS,
    ModU,
    ModS,
    Shl,
    ShrU,
    ShrS,
    And,
    Or,
    Xor,
    Not,
    Neg,
    Any,
    All,
    Parity,
    Icmp(u8),
    Mux,
    Concat(u8),
    Extract(u8, u8),
    Replicate(u8),
}

#[derive(Arbitrary, Debug)]
struct Case {
    op: Op,
    width: u8,
    a: u128,
    b: u128,
}

fn mask(w: u32) -> u128 {
    if w >= 128 {
        u128::MAX
    } else {
        (1u128 << w) - 1
    }
}

fn sext(v: u128, w: u32) -> i128 {
    let shift = 128 - w;
    ((v << shift) as i128) >> shift
}

fn apint(v: u128, w: u32) -> APInt {
    APInt::from_u128(v & mask(w), NonZero::new(w as usize).unwrap())
}

/// Check `got` against the expected `(value, width)`.
fn check(case: &Case, got: Result<APInt, EvalError>, want: Option<(u128, u32)>) {
    match (got, want) {
        (Ok(v), Some((want, w))) => {
            assert_eq!(v.bw(), w as usize, "{case:?}: wrong result width");
            assert_eq!(
                v.to_u128() & mask(w),
                want & mask(w),
                "{case:?}: wrong value"
            );
        }
        (Err(EvalError::DivisionByZero | EvalError::RemainderByZero), None) => {}
        (got, want) => panic!("{case:?}: got {got:?}, expected {want:?}"),
    }
}

const PREDICATES: [ICmpPredicate; 10] = [
    ICmpPredicate::EQ,
    ICmpPredicate::NE,
    ICmpPredicate::SLT,
    ICmpPredicate::SLE,
    ICmpPredicate::SGT,
    ICmpPredicate::SGE,
    ICmpPredicate::ULT,
    ICmpPredicate::ULE,
    ICmpPredicate::UGT,
    ICmpPredicate::UGE,
];

fuzz_target!(|case: Case| {
    let w = 1 + u32::from(case.width) % 128;
    let (a, b) = (case.a & mask(w), case.b & mask(w));
    let (x, y) = (apint(a, w), apint(b, w));
    let (sa, sb) = (sext(a, w), sext(b, w));
    let bit = |v: bool| Some((v as u128, 1));
    let full = |v: u128| Some((v, w));

    match case.op {
        Op::Add => check(&case, eval_add(&x, &y), full(a.wrapping_add(b))),
        Op::Sub => check(&case, eval_sub(&x, &y), full(a.wrapping_sub(b))),
        Op::Mul => check(&case, eval_mul(&x, &y), full(a.wrapping_mul(b))),
        Op::DivU => check(&case, eval_divu(&x, &y), (b != 0).then(|| (a / b, w))),
        Op::ModU => check(&case, eval_modu(&x, &y), (b != 0).then(|| (a % b, w))),
        // Signed overflow (MIN / -1) wraps, as in SystemVerilog.
        Op::DivS => check(
            &case,
            eval_divs(&x, &y),
            (b != 0).then(|| (sa.wrapping_div(sb) as u128, w)),
        ),
        Op::ModS => check(
            &case,
            eval_mods(&x, &y),
            (b != 0).then(|| (sa.wrapping_rem(sb) as u128, w)),
        ),
        // Amounts at or above the width give 0, or the sign for shrs.
        Op::Shl => check(
            &case,
            eval_shl(&x, &y),
            full(if b >= w as u128 { 0 } else { a << b }),
        ),
        Op::ShrU => check(
            &case,
            eval_shru(&x, &y),
            full(if b >= w as u128 { 0 } else { a >> b }),
        ),
        Op::ShrS => {
            let want = if b >= w as u128 {
                if sa < 0 { u128::MAX } else { 0 }
            } else {
                (sa >> b) as u128
            };
            check(&case, eval_shrs(&x, &y), full(want))
        }
        Op::And => check(&case, eval_and(&[&x, &y]), full(a & b)),
        Op::Or => check(&case, eval_or(&[&x, &y]), full(a | b)),
        Op::Xor => check(&case, eval_xor(&[&x, &y]), full(a ^ b)),
        Op::Not => check(&case, eval_not(&x), full(!a)),
        Op::Neg => check(&case, eval_neg(&x), full(a.wrapping_neg())),
        Op::Any => check(&case, Ok(eval_any(&x)), bit(a != 0)),
        Op::All => check(&case, eval_all(&x), bit(a == mask(w))),
        Op::Parity => check(&case, Ok(eval_parity(&x)), bit(a.count_ones() % 2 == 1)),
        Op::Icmp(p) => {
            let pred = PREDICATES[usize::from(p) % PREDICATES.len()];
            let want = match pred {
                ICmpPredicate::EQ => a == b,
                ICmpPredicate::NE => a != b,
                ICmpPredicate::SLT => sa < sb,
                ICmpPredicate::SLE => sa <= sb,
                ICmpPredicate::SGT => sa > sb,
                ICmpPredicate::SGE => sa >= sb,
                ICmpPredicate::ULT => a < b,
                ICmpPredicate::ULE => a <= b,
                ICmpPredicate::UGT => a > b,
                ICmpPredicate::UGE => a >= b,
            };
            check(&case, eval_icmp(pred, &x, &y), bit(want))
        }
        Op::Mux => {
            let cond = apint(b & 1, 1);
            check(
                &case,
                eval_mux(&cond, &x, &apint(!a, w)),
                full(if b & 1 == 1 { a } else { !a }),
            )
        }
        Op::Concat(w2) => {
            // Keep the total within 128 bits so the reference fits in a u128.
            if w == 128 {
                return;
            }
            let w2 = 1 + u32::from(w2) % (128 - w);
            let lo = b & mask(w2);
            let total = w + w2;
            check(
                &case,
                eval_concat(&[&x, &apint(lo, w2)]),
                Some(((a << w2) | lo, total)),
            )
        }
        Op::Extract(low, len) => {
            let low = u32::from(low) % w;
            let len = 1 + u32::from(len) % (w - low);
            let got = eval_extract(&x, low as usize, len as usize);
            check(&case, got, Some((a >> low, len)))
        }
        Op::Replicate(n) => {
            let count = 1 + u32::from(n) % (128 / w);
            let want = (0..count).fold(0u128, |acc, i| acc | (a << (i * w)));
            check(
                &case,
                eval_replicate(&x, count as usize),
                Some((want, w * count)),
            )
        }
    }
});
